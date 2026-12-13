//! Charge GPU : raymarching volumétrique lourd (WGSL), mesure des FPS.
//! Le test tourne dans un processus séparé (`rga-tools.exe --gpu-test`) : un plantage du pilote
//! graphique n'emporte que la fenêtre 3D, et le diagnostic continue.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};

// ───────────────────────── Côté diagnostic ─────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub fps: Vec<f64>,
    pub score: Vec<f64>,
    pub renderer: Option<String>,
    pub error: Option<String>,
}

pub struct Run {
    child: Option<Child>,
    stats: Arc<Mutex<Stats>>,
}

pub fn start() -> Run {
    let stats = Arc::new(Mutex::new(Stats::default()));
    let exe = std::env::current_exe().unwrap_or_default();
    let child = Command::new(exe).arg("--gpu-test").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let child = match child {
        Ok(mut c) => {
            if let Some(out) = c.stdout.take() {
                let st = stats.clone();
                std::thread::spawn(move || {
                    for line in BufReader::new(out).lines() {
                        let Ok(l) = line else { break };
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(&l) else { continue };
                        let mut s = st.lock().unwrap();
                        if let Some(e) = v.get("error").and_then(|x| x.as_str()) {
                            s.error.get_or_insert_with(|| e.to_string());
                        }
                        if let Some(f) = v.get("fps").and_then(|x| x.as_f64()) {
                            s.fps.push(f);
                        }
                        if let Some(f) = v.get("score").and_then(|x| x.as_f64()) {
                            s.score.push(f);
                        }
                        if let Some(r) = v.get("renderer").and_then(|x| x.as_str()) {
                            s.renderer = Some(r.to_string());
                        }
                    }
                });
            }
            Some(c)
        }
        Err(e) => {
            stats.lock().unwrap().error = Some(format!("Impossible de lancer le test 3D ({e})"));
            None
        }
    };
    Run { child, stats }
}

impl Run {
    pub fn stop(mut self) -> Stats {
        if let Some(c) = self.child.as_mut() {
            // Arrêt prématuré = plantage du rendu 3D.
            if let Ok(Some(st)) = c.try_wait() {
                let mut s = self.stats.lock().unwrap();
                if s.error.is_none() && !st.success() {
                    s.error = Some("Le processus de rendu 3D s'est arrêté (crash GPU / pilote)".into());
                } else if s.error.is_none() && s.fps.is_empty() {
                    s.error = Some("La fenêtre 3D s'est fermée avant la fin du test".into());
                }
            }
            let _ = c.kill();
            let _ = c.wait();
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        self.stats.lock().unwrap().clone()
    }
}

// ───────────────────────── Fenêtre de test (processus fils) ─────────────────────────

const SHADER: &str = r#"
struct U { r: vec2<f32>, t: f32, steps: i32 };
@group(0) @binding(0) var<uniform> u: U;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
  return vec4<f32>(p[i], 0.0, 1.0);
}

fn rot(a: f32) -> mat2x2<f32> { let c = cos(a); let s = sin(a); return mat2x2<f32>(c, -s, s, c); }

fn map(p0: vec3<f32>) -> f32 {
  var p = p0;
  let a = p.xz * rot(u.t * 0.3); p = vec3<f32>(a.x, p.y, a.y);
  let b = p.xy * rot(u.t * 0.2); p = vec3<f32>(b.x, b.y, p.z);
  var d = 1e9; var q = p;
  for (var i = 0; i < 8; i++) {
    q = abs(q) - vec3<f32>(0.6, 0.4, 0.5);
    let c = q.xy * rot(0.7 + u.t * 0.05); q = vec3<f32>(c.x, c.y, q.z);
    let e = q.yz * rot(0.4); q = vec3<f32>(q.x, e.x, e.y);
    d = min(d, length(q) - 0.18);
  }
  return min(d, length(p) - 0.9 + 0.08 * sin(10.0 * p.x + u.t) * sin(10.0 * p.y) * sin(10.0 * p.z));
}

@fragment fn fs(@builtin(position) fc: vec4<f32>) -> @location(0) vec4<f32> {
  var uv = (fc.xy - 0.5 * u.r) / u.r.y; uv.y = -uv.y;
  let ro = vec3<f32>(0.0, 0.0, -3.2); let rd = normalize(vec3<f32>(uv, 1.3));
  var d = 0.0; var g = 0.0;
  for (var i = 0; i < 512; i++) {
    if (i >= u.steps) { break; }
    let p = ro + rd * d; let h = map(p);
    g += 0.012 / (0.02 + abs(h));
    if (h < 0.001 || d > 12.0) { break; }
    d += h * 0.6;
  }
  let p = ro + rd * d; let e = vec2<f32>(0.001, 0.0);
  let n = normalize(vec3<f32>(map(p + e.xyy) - map(p - e.xyy), map(p + e.yxy) - map(p - e.yxy), map(p + e.yyx) - map(p - e.yyx)));
  let l = max(dot(n, normalize(vec3<f32>(0.6, 0.8, -0.5))), 0.0);
  var col = select(vec3<f32>(0.0), mix(vec3<f32>(0.75, 0.08, 0.12), vec3<f32>(1.0, 0.85, 0.8), l), d < 12.0);
  col += g * 0.02 * vec3<f32>(0.9, 0.2, 0.25);
  return vec4<f32>(pow(col, vec3<f32>(0.8)), 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    r: [f32; 2],
    t: f32,
    steps: i32,
}

struct Res {
    pipeline: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

struct Draw {
    t: f32,
    passes: u32,
}

impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        sd: &egui_wgpu::ScreenDescriptor,
        _enc: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(r) = res.get::<Res>() {
            let u = Uniforms { r: [sd.size_in_pixels[0] as f32, sd.size_in_pixels[1] as f32], t: self.t, steps: 96 };
            queue.write_buffer(&r.ubuf, 0, bytemuck::bytes_of(&u));
        }
        vec![]
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, rp: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        if let Some(r) = res.get::<Res>() {
            rp.set_pipeline(&r.pipeline);
            rp.set_bind_group(0, &r.bind, &[]);
            for _ in 0..self.passes {
                rp.draw(0..3, 0..1);
            }
        }
    }
}

fn report(v: serde_json::Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}");
    let _ = o.flush();
}

struct GpuApp {
    renderer: String,
    t0: Instant,
    last: Instant,
    frames: u32,
    draws: u32,
    passes: u32,
    refresh: u32,
    fps: u32,
    score: u32,
    ok: bool,
}

impl GpuApp {
    fn new(cc: &eframe::CreationContext) -> Self {
        let Some(rs) = cc.wgpu_render_state.as_ref() else {
            report(serde_json::json!({ "error": "Accélération 3D indisponible (pilote graphique manquant ou GPU non pris en charge)" }));
            return Self::empty(String::new(), false);
        };
        let info = rs.adapter.get_info();
        let renderer = format!("{} ({:?})", info.name, info.backend);
        let device = &rs.device;
        device.set_device_lost_callback(|_reason, msg| {
            report(serde_json::json!({ "error": format!("Périphérique 3D perdu (crash ou réinitialisation du pilote graphique) : {msg}") }));
            std::process::exit(3);
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rga-gpu"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rga-gpu"),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(rs.target_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        rs.renderer.write().callback_resources.insert(Res { pipeline, ubuf, bind });
        report(serde_json::json!({ "renderer": renderer }));
        Self::empty(renderer, true)
    }

    fn empty(renderer: String, ok: bool) -> Self {
        let now = Instant::now();
        Self { renderer, t0: now, last: now, frames: 0, draws: 0, passes: 1, refresh: 0, fps: 0, score: 0, ok }
    }
}

impl eframe::App for GpuApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
        if self.ok {
            let cb = egui_wgpu::Callback::new_paint_callback(rect, Draw { t: self.t0.elapsed().as_secs_f32(), passes: self.passes });
            ui.painter().add(cb);
            self.frames += 1;
            self.draws += self.passes;
            let dt = self.last.elapsed().as_secs_f64();
            if dt >= 1.0 {
                self.fps = (self.frames as f64 / dt).round() as u32;
                self.score = (self.draws as f64 / dt).round() as u32;
                if self.refresh == 0 {
                    self.refresh = self.fps.max(1);
                }
                // Charge adaptative : plus de passes tant que le GPU suit la synchro verticale.
                if self.fps as f64 >= self.refresh as f64 * 0.9 && self.passes < 64 {
                    self.passes = 64.min((self.passes as f64 * 1.5).ceil() as u32);
                } else if (self.fps as f64) < self.refresh as f64 * 0.5 && self.passes > 1 {
                    self.passes -= 1;
                }
                report(serde_json::json!({ "fps": self.fps, "score": self.score, "passes": self.passes, "renderer": self.renderer }));
                self.frames = 0;
                self.draws = 0;
                self.last = Instant::now();
            }
            ui.ctx().request_repaint();
        }
        let hud = format!(
            "{} FPS · {}{}",
            if self.fps > 0 { self.fps.to_string() } else { "—".into() },
            if self.renderer.is_empty() { "Test 3D RGA Tools" } else { &self.renderer },
            if self.score > 0 { format!(" · {} passes/s", self.score) } else { String::new() }
        );
        let font = egui::FontId::proportional(14.0);
        let galley = ui.painter().layout_no_wrap(hud, font, egui::Color32::WHITE);
        let r = egui::Rect::from_min_size(rect.min + egui::vec2(12.0, 10.0), galley.size() + egui::vec2(20.0, 12.0));
        ui.painter().rect_filled(r, 6.0, egui::Color32::from_black_alpha(140));
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 0.0, crate::ui::theme::RED);
        ui.painter().galley(r.min + egui::vec2(11.0, 6.0), galley, egui::Color32::WHITE);
    }
}

/// Point d'entrée du processus fils.
pub fn run_window() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RGA Tools — Test GPU")
            .with_inner_size([960.0, 540.0])
            .with_icon(crate::ui::app_icon()),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let r = eframe::run_native("RGA Tools — Test GPU", options, Box::new(|cc| Ok(Box::new(GpuApp::new(cc)))));
    if let Err(e) = r {
        report(serde_json::json!({ "error": format!("Accélération 3D indisponible : {e}") }));
        std::process::exit(2);
    }
}
