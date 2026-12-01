# Build a Gaming Intelligence profile import from an export (input) and preset-plan.json ($plan, via --slurpfile plan).
# Picture values per mode from the plan; shared settings forced to the owner's choices in every profile so an import can
# never bring an old one back. Indexes are GI's own list positions (read from its screens and XAML bindings).
def modes: ["Eco","User","Premium Color","FPS","Racing","RTS","RPG","Black-White","sRGB","Adobe RGB","Display P3"];
def ct: {"5000K":0,"6500K":1,"7500K":2,"9300K":3,"10000K":4,"Customize":5};
def gamma: {"Native":0,"1.8":1,"2.0":2,"2.2":3,"2.4":4,"2.6":5};
def ie: {"Off":0,"Level 1":1,"Level 2":2,"Level 3":3,"Level 4":4,"Level 5":5};
def setv($v): if . == null then . else .CmdValue = $v end;
($plan[0].modes | map({key: .mode, value: .}) | from_entries) as $p
| map(
    (modes[.CurMode.CmdValue]) as $name | ($p[$name]) as $m
    | if $m == null then . else
        .Image.Brightness |= setv($m.brightness)
      | .Image.Sharpness |= setv($m.sharpness)
      | (if $m.colourTemp then .Image.ColorTemperauter |= setv(ct[$m.colourTemp]) else . end)
      | .Image.Gamma |= setv(gamma[$m.gamma])
      | .Perfessional.ContrastEnhance |= setv(ie[$m.imageEnhancement])
      | (if $m.lowBlueLight != null and .Perfessional.EyeCare.Enabled then .Perfessional.EyeCare |= setv(if $m.lowBlueLight then 1 else 0 end) else . end)
      end
    # Shared settings, the same in every profile:
    | .Gaming.AICareSensor |= setv(0)
    | .Gaming.AICareSensorAdaptiveDim |= setv(0)
    | .Gaming.AI_Vision |= setv(0)
    | .Gaming.AIBrightness |= setv(0)
    | .Gaming.AILightSensor |= setv(0)
    | .Gaming.AICrosshairSwitch |= setv(0)
    | .Gaming.MotionBlurFree |= setv(0)
    | .Gaming.AdaptiveSync |= setv(1)
    | .Gaming.FPSCounter |= setv(0)
    | .Gaming.GameTimer |= setv(0)
    | .Gaming.OptixScope |= setv(0)
    | .Gaming.HDMIConsoleMode |= setv(0)
    | .Gaming.UltraLowLatency |= setv(1)
    | .Global.HDMICEC |= setv(0)
    | .Global.HDMI2_1 |= setv(0)
    | .Global.UltraLowPower |= setv(0)
    | .Global.ECOMode |= setv(0)
    | .MSIOLEDCare.BoundaryDetection |= setv(0)
    | .MSIOLEDCare.V_SplitDetection |= setv(0)
    | .MSIOLEDCare.AutoDIMControl |= setv(0)
    | .MSIOLEDCare.TextDetection |= setv(0)
    | .MSIOLEDCare.CrosshairDetection |= setv(0)
    | .MSIOLEDCare.MultiLogoDetection |= setv(1)
    | .MSIOLEDCare.MultiLogoDetectionReducingLevel |= setv(0)
    | .MSIOLEDCare.MultiIconDetection |= setv(1)
    | .MSIOLEDCare.MultiIconDetectionReducingLevel |= setv(0)
    | .MSIOLEDCare.TaskbarDetection |= setv(1)
    | .MSIOLEDCare.StaticScreenDetection |= setv(1)
    | .MSIOLEDCare.StaticScreenDetectionStartin |= setv(1)
    | .MSIOLEDCare.StaticScreenDetectionReducingLevel |= setv(0)
  )
