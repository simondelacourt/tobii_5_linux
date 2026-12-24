# SPDX-License-Identifier: GPL-3.0-only
# The protocol writes only to our private properties. Apply offsets relative
# to the aircraft's pilot seat and release the view when packets stop.
var root = "/sim/current-view/";
var input = "/headway/";
var keys = ["heading-offset-deg", "pitch-offset-deg", "roll-offset-deg",
            "x-offset-m", "y-offset-m", "z-offset-m"];
var limits = [180, 90, 45, 0.25, 0.20, 0.30];
var last = nil;
var timer = nil;
var seat = nil;
var apply = func(active) {
    if (getprop(root ~ "view-number") != 0) {
        seat = nil;
        return;
    }
    # The current-view config can omit the aircraft-specific translations.
    # Snapshot all axes before changing any of them.
    if (seat == nil) {
        if (!active) return;
        seat = [];
        foreach (var key; keys) append(seat, getprop(root ~ key) or 0);
    }
    for (var i = 0; i < size(keys); i += 1) {
        var base = seat[i];
        var delta = active ? getprop(input ~ keys[i]) : 0;
        if (delta == nil or !(abs(delta) <= limits[i])) delta = 0;
        setprop(root ~ keys[i], base + delta);
    }
};
var main = func(addon) {
    setlistener(input ~ "sequence", func {
        last = systime();
        apply(1);
    }, 0, 1);
    timer = maketimer(0.1, func {
        if (last != nil and systime() - last > 0.45) {
            apply(0);
            seat = nil;
            last = nil;
        }
    });
    timer.simulatedTime = 0;
    timer.start();
};
