# One line per mode from a Gaming Intelligence profile export.
def modes: ["Eco","User","Premium Color","FPS","Racing","RTS","RPG","Black-White","sRGB","Adobe RGB","Display P3"];
def v($o): if $o == null then "-" else ($o.CmdValue|tostring) + (if $o.Enabled then "" else "x" end) end;
.[] | . as $p | .Image as $i |
[ modes[$p.CurMode.CmdValue], "type=\($p.Type)",
  "Bri=\(v($i.Brightness))", "Con=\(v($i.Contrast))", "Shp=\(v($i.Sharpness))", "Sat=\(v($i.Saturation))",
  "CT=\(v($i.ColorTemperauter))", "RGB=\(v($i.ColorR))/\(v($i.ColorG))/\(v($i.ColorB))", "Gam=\(v($i.Gamma))",
  "6ax=\([$i.SixAxisColorR,$i.SixAxisColorG,$i.SixAxisColorB,$i.SixAxisColorC,$i.SixAxisColorM,$i.SixAxisColorY] | map(v(.)) | join(","))",
  "Hue=\(v($i.Hue))", "LD=\(v($i.LocalDimming))", "Unif=\(v($i.BrightnessUniformity))"
] | join(" ")
