# Set Colour Temperature to Customize and the RGB gains for the modes in $gains[0] ({"Eco":[r,g,b], ...}), and the
# gamma index for the modes in $gamma[0] ({"Eco":3, ...}; optional). Input: a GI profile export (array of 11 profiles).
def modes: ["Eco","User","Premium Color","FPS","Racing","RTS","RPG","Black-White","sRGB","Adobe RGB","Display P3"];
map(
  (modes[.CurMode.CmdValue]) as $name
  | if ($gains[0][$name]) then
      .Image.ColorTemperauter.CmdValue = 5
      | .Image.ColorR.CmdValue = $gains[0][$name][0]
      | .Image.ColorG.CmdValue = $gains[0][$name][1]
      | .Image.ColorB.CmdValue = $gains[0][$name][2]
    else . end
  | if ($gamma[0][$name] != null) then .Image.Gamma.CmdValue = $gamma[0][$name] else . end
)
