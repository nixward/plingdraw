#!/usr/bin/env python3
"""Static census of an unsqueezed RISC OS ARM application image loaded at 0x8000.

Recovers Norcroft C embedded function names (name string followed by a
0xFF0000nn marker word immediately before the function prologue) and
counts SWI instructions. Read-only; prints JSON to stdout.

Usage: arm_census.py <image.bin> [base_hex]
"""

import json
import struct
import sys
from collections import Counter

# Small table of SWI chunk names relevant to !Draw (low 18 bits, X bit cleared).
SWI_NAMES = {
    0x00: "OS_WriteC", 0x02: "OS_Write0", 0x05: "OS_CLI", 0x06: "OS_Byte",
    0x07: "OS_Word", 0x08: "OS_File", 0x09: "OS_Args", 0x0C: "OS_GBPB",
    0x0D: "OS_Find", 0x10: "OS_GetEnv", 0x11: "OS_Exit", 0x1D: "OS_Heap",
    0x1E: "OS_Module", 0x2B: "OS_GenerateError", 0x2E: "OS_SpriteOp",
    0x31: "OS_ReadVduVariables", 0x35: "OS_ReadModeVariable", 0x45: "OS_Plot",
    0x40080: "Font_CacheAddr", 0x40081: "Font_FindFont", 0x40082: "Font_LoseFont",
    0x40086: "Font_Paint", 0x40088: "Font_ConverttoOS", 0x40089: "Font_Converttopoints",
    0x4008B: "Font_SetFont", 0x40093: "Font_SetPalette", 0x4009B: "Font_ListFonts",
    0x400A1: "Font_ScanString",
    0x400C0: "Wimp_Initialise", 0x400C1: "Wimp_CreateWindow", 0x400C2: "Wimp_CreateIcon",
    0x400C3: "Wimp_DeleteWindow", 0x400C5: "Wimp_OpenWindow", 0x400C6: "Wimp_CloseWindow",
    0x400C7: "Wimp_Poll", 0x400C8: "Wimp_RedrawWindow", 0x400C9: "Wimp_UpdateWindow",
    0x400CA: "Wimp_GetRectangle", 0x400CB: "Wimp_GetWindowState", 0x400CC: "Wimp_GetWindowInfo",
    0x400CE: "Wimp_GetIconState", 0x400CF: "Wimp_GetPointerInfo", 0x400D0: "Wimp_DragBox",
    0x400D1: "Wimp_ForceRedraw", 0x400D2: "Wimp_SetCaretPosition", 0x400D4: "Wimp_CreateMenu",
    0x400D5: "Wimp_DecodeMenu", 0x400D6: "Wimp_WhichIcon", 0x400D7: "Wimp_SetExtent",
    0x400D8: "Wimp_SetPointerShape", 0x400D9: "Wimp_OpenTemplate", 0x400DA: "Wimp_CloseTemplate",
    0x400DB: "Wimp_LoadTemplate", 0x400DD: "Wimp_ProcessKey", 0x400DF: "Wimp_StartTask",
    0x400E2: "Wimp_SetColour", 0x400E4: "Wimp_SendMessage", 0x400E7: "Wimp_SpriteOp",
    0x400E8: "Wimp_BaseOfSprites", 0x400ED: "Wimp_CreateSubMenu",
    0x40700: "Draw_ProcessPath", 0x40702: "Draw_Fill", 0x40703: "Draw_Stroke",
    0x40704: "Draw_StrokePath", 0x40705: "Draw_FlattenPath", 0x40706: "Draw_TransformPath",
    0x40740: "ColourTrans_SelectTable", 0x40741: "ColourTrans_SelectGCOLTable",
    0x40742: "ColourTrans_ReturnGCOL", 0x40743: "ColourTrans_SetGCOL",
    0x40744: "ColourTrans_ReturnColourNumber", 0x40745: "ColourTrans_ReturnGCOLForMode",
    0x4074C: "ColourTrans_SetFontColours", 0x4074F: "ColourTrans_SetOppGCOL",
    0x40754: "ColourTrans_GenerateTable",
    0x45540: "DrawFile_Render", 0x45541: "DrawFile_BBox", 0x45542: "DrawFile_DeclareFonts",
    0x47AC0: "ColourPicker_RegisterModel", 0x47AC2: "ColourPicker_OpenDialogue",
    0x80140: "PDriver_Info", 0x80145: "PDriver_SelectJob", 0x8014B: "PDriver_GiveRectangle",
    0x8014C: "PDriver_DrawPage", 0x8014D: "PDriver_GetRectangle",
}


def main() -> None:
    path = sys.argv[1]
    base = int(sys.argv[2], 16) if len(sys.argv) > 2 else 0x8000
    img = open(path, "rb").read()
    nwords = len(img) // 4
    words = struct.unpack_from(f"<{nwords}I", img)

    functions = []
    for i, w in enumerate(words):
        if (w & 0xFFFFFF00) == 0xFF000000:
            name_len = w & 0xFF
            start = i * 4 - name_len
            if name_len == 0 or start < 0:
                continue
            raw = img[start:i * 4].split(b"\0", 1)[0]
            if raw and all(32 < c < 127 for c in raw):
                functions.append({"addr": f"0x{base + (i + 1) * 4:05x}", "name": raw.decode()})

    swis = Counter()
    for w in words:
        if (w & 0x0F000000) == 0x0F000000 and (w >> 28) != 0xF:
            num = w & 0x00FDFFFF  # strip condition + X bit
            swis[SWI_NAMES.get(num, f"0x{num:05x}")] += 1

    # SWIs dispatched through OS_CallASWI/OS_CallASWIR12 veneers carry their
    # numbers in literal pools: count any word equal to a known SWI (X or not).
    pool = Counter()
    for w in words:
        num = w & ~0x20000
        if num >= 0x40000 and num in SWI_NAMES and (w >> 18) == (num >> 18):
            pool[SWI_NAMES[num]] += 1

    json.dump(
        {
            "image": path,
            "base": f"0x{base:x}",
            "bytes": len(img),
            "norcroft_function_names": len(functions),
            "functions": functions,
            "direct_swi_census": dict(swis.most_common()),
            "literal_pool_swi_census": dict(pool.most_common()),
        },
        sys.stdout,
        indent=1,
    )


if __name__ == "__main__":
    main()
