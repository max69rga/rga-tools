//! Profils « en un clic » : enchaînements d'actions courantes, sans surveillance.
//! Chaque résultat est noté dans le journal (et donc dans la fiche d'intervention ouverte) ;
//! les profils qui encadrent le travail de deux diagnostics alimentent le tableau avant / après.

use crate::diag::DiagResult;
use crate::util::{self, Level, log};

pub enum Step {
    Restore,
    /// Logiciels d'un groupe du catalogue.
    SoftGroup(&'static str),
    /// Logiciels précis du catalogue.
    Soft(&'static [&'static str]),
    Clean,
    Sfc,
    /// Optimisations gaming (le plan d'alimentation est ignoré sur un portable).
    Tweaks(&'static [&'static str]),
    /// Diagnostic rapide ; le texte précise son rôle (avant, après, final).
    Diag(&'static str),
}

impl Step {
    pub fn label(&self) -> String {
        match self {
            Step::Restore => "Point de restauration".into(),
            Step::SoftGroup(g) => format!("Logiciels {}", crate::catalog::current().groups.iter().find(|x| x.id == *g).map(|x| x.title.to_lowercase()).unwrap_or_else(|| g.to_string())),
            Step::Soft(ids) => {
                let names: Vec<&str> = ids.iter().filter_map(|id| crate::catalog::program(id).map(|p| p.name)).collect();
                format!("Installation : {}", names.join(", "))
            }
            Step::Clean => "Nettoyage des fichiers temporaires".into(),
            Step::Sfc => "Vérification des fichiers système (SFC)".into(),
            Step::Tweaks(_) => "Optimisations gaming".into(),
            Step::Diag(what) => format!("Diagnostic rapide ({what})"),
        }
    }
}

pub struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub desc: &'static str,
    /// Durée indicative.
    pub duration: &'static str,
    pub steps: &'static [Step],
}

pub const PROFILES: &[Profile] = &[
    Profile {
        id: "new",
        name: "PC neuf ou réinstallé",
        icon: "pc",
        desc: "Installe les logiciels essentiels, nettoie, puis vérifie le PC.",
        duration: "15 à 25 min",
        steps: &[Step::Restore, Step::SoftGroup("essentiels"), Step::Clean, Step::Diag("final")],
    },
    Profile {
        id: "clean",
        name: "Nettoyage complet",
        icon: "broom",
        desc: "Diagnostic avant, nettoyage et réparation de Windows, diagnostic après : le gain apparaît sur la fiche.",
        duration: "20 à 35 min",
        steps: &[Step::Diag("avant"), Step::Restore, Step::Clean, Step::Sfc, Step::Diag("après")],
    },
    Profile {
        id: "gaming",
        name: "PC gaming",
        icon: "gpu",
        desc: "Bibliothèques des jeux, Steam et Discord, optimisations Windows, encadrés par deux diagnostics.",
        duration: "15 à 25 min",
        steps: &[Step::Diag("avant"), Step::Restore, Step::Soft(&["vcredist", "steam", "discord"]), Step::Tweaks(&["game_mode", "game_dvr", "hags", "power", "mouse"]), Step::Diag("après")],
    },
];

pub fn get(id: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.id == id)
}

/// Exécute un profil, étape par étape. `on_diag` reçoit le début (None) puis le résultat de chaque diagnostic.
/// Renvoie (étapes réussies, étapes).
pub fn run(p: &Profile, settings: &crate::settings::Settings, is64: bool, mut on_diag: impl FnMut(Option<Result<Option<DiagResult>, String>>)) -> (usize, usize) {
    let n = p.steps.len();
    let mut ok = 0;
    log(format!("Profil « {} » : {n} étapes, sans intervention de votre part.", p.name), Level::Info);
    for (k, step) in p.steps.iter().enumerate() {
        let label = step.label();
        log(format!("— Étape {}/{n} : {label}", k + 1), Level::Info);
        util::progress("global", (k * 100 / n) as i32, &format!("{} — {label} ({}/{n})", p.name, k + 1));
        let done = match step {
            Step::Restore => {
                // Un seul point par 24 h est autorisé par Windows : un refus n'arrête pas le profil.
                crate::actions::restore_point();
                true
            }
            Step::SoftGroup(g) => {
                let items: Vec<(String, bool)> = crate::catalog::programs().iter().filter(|x| x.group == *g).map(|x| (x.id.to_string(), !is64)).collect();
                crate::actions::soft_install(&items) == items.len()
            }
            Step::Soft(ids) => {
                let items: Vec<(String, bool)> = ids.iter().filter(|id| crate::catalog::program(id).is_some()).map(|id| (id.to_string(), !is64)).collect();
                crate::actions::soft_install(&items) == items.len()
            }
            Step::Clean => {
                crate::actions::clean_temp();
                true
            }
            Step::Sfc => {
                crate::actions::repair("sfc");
                true
            }
            Step::Tweaks(ids) => {
                let laptop = crate::gaming::hardware().laptop;
                let ids: Vec<&str> = ids.iter().copied().filter(|id| !(laptop && *id == "power")).collect();
                if laptop {
                    log("   PC portable : plan d'alimentation laissé tel quel (autonomie).", Level::Info);
                }
                crate::gaming::apply(&ids, true) == ids.len()
            }
            Step::Diag(_) => {
                on_diag(None);
                let r = crate::diag::run_and_save("quick", format!("Profil {}", p.name), settings);
                let good = matches!(r, Ok(Some(_)));
                let cancelled = matches!(r, Ok(None));
                on_diag(Some(r));
                if cancelled {
                    log(format!("Profil « {} » arrêté : diagnostic annulé.", p.name), Level::Warn);
                    util::progress("global", 0, "Prêt");
                    return (ok, n);
                }
                good
            }
        };
        if done {
            ok += 1;
        }
    }
    util::progress("global", 100, "Terminé");
    let lv = if ok == n { Level::Success } else { Level::Warn };
    log(format!("Profil « {} » terminé : {ok}/{n} étape(s) réussie(s).", p.name), lv);
    (ok, n)
}
