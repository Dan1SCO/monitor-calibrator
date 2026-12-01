# PushFPS preferences for an accurate, untouched console picture: no AI enhancement, no NIS sharpening, and a look that
# keeps the console's light, detail, colour and hue if enhancement is ever turned back on (README lines 787-825).
def neutral_look: .look.tone = 0 | .look.structure = 0 | .look.fine.color = 0 | .look.fine.hue = 0;
.nisSharpness = 0
| .pushProfiles |= (fromjson
    | .consoles |= with_entries(.value |= (.enhance = false | neutral_look))
    | .games |= map(.enhance = false | neutral_look)
    | tojson)
