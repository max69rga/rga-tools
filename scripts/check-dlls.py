"""Refuse un exe qui dépend d'une DLL absente d'un Windows neuf (runtime Visual C++).

Usage : python scripts/check-dlls.py target/release/rga-tools.exe
"""
import re
import struct
import sys

# Runtime Visual C++ (redistribuable) et CRT universel : doivent être liés dans l'exe.
FORBIDDEN = re.compile(r"^(vcruntime|msvcp|msvcr|concrt|vcomp|ucrtbase|api-ms-win-crt-)", re.I)


def imports(data):
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    count, opt_size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    dirs = opt + (112 if struct.unpack_from("<H", data, opt)[0] == 0x20B else 96)
    sections = [struct.unpack_from("<IIII", data, opt + opt_size + 40 * i + 8) for i in range(count)]

    def offset(rva):
        for vsize, va, rsize, raw in sections:
            if va <= rva < va + max(vsize, rsize):
                return rva - va + raw
        raise ValueError(f"adresse hors sections : {rva:#x}")

    names = []
    # (répertoire, taille d'une entrée, position du nom) : imports normaux puis différés.
    for index, size, pos in ((1, 20, 12), (13, 32, 4)):
        rva = struct.unpack_from("<I", data, dirs + 8 * index)[0]
        if not rva:
            continue
        o = offset(rva)
        while name := struct.unpack_from("<I", data, o + pos)[0]:
            n = offset(name)
            names.append(data[n : data.index(b"\0", n)].decode())
            o += size
    return sorted(set(n.lower() for n in names))


dlls = imports(open(sys.argv[1], "rb").read())
print("DLL requises :", ", ".join(dlls))
bad = [d for d in dlls if FORBIDDEN.match(d)]
if not dlls or bad:
    sys.exit("ERREUR : DLL absentes d'un Windows neuf : " + (", ".join(bad) or "aucun import lu"))
print("OK : aucun runtime Visual C++ à installer.")
