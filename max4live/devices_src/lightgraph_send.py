"""Lightgraph Send: an audio effect that turns a track (e.g. the DJ mix coming in from the
mixer) into OSC events for the Lightgraph engine.

Audio passes through untouched. The input is split into three bands with 2-pole state-variable
filters (Low: lowpass ~150 Hz = kicks, Mid: bandpass ~1.5 kHz = snares/claps, High: highpass
~7 kHz = hats). Each band runs its own transient detector (a fast envelope jumping Sens dB above a
slow one, and above that band's Gate). On an onset the detector tracks the peak for 5 ms and fires
a hit with that peak as velocity.

OSC goes to 127.0.0.1:<Port> (default 9100). <ch> is the device's Channel (1-16), so several
instances on several tracks can drive different nodes:

    /lg/<ch>/hit/low   <velocity 0-1>    on each transient in that band (also mid, high)
    /lg/<ch>/env/low   <level 0-1>       ~60 Hz while the level moves  (also mid, high, full)

Contract with the engine: engine/src/nodes/lightgraph_in.rs parses exactly these addresses.
Change both together.
"""

from string import Template

from m4l.patch import Patch
from _kit import bind, init_on_load

BANDS = [("lo", "low", "Low"), ("mi", "mid", "Mid"), ("hi", "high", "High")]

HEADER = """\
Param p_sens_lo(8);
Param p_sens_mi(6);
Param p_sens_hi(6);
Param p_gate_lo(-40);
Param p_gate_mi(-45);
Param p_gate_hi(-50);
Param p_hold(80);
Param p_smooth(150);
Param p_f_lo(150);
Param p_f_mi(1500);
Param p_f_hi(7000);

History lo_s1(0);
History lo_s2(0);
History mi_s1(0);
History mi_s2(0);
History hi_s1(0);
History hi_s2(0);
History fu_ef(0);
History fu_eo(0);
"""

BAND_DECLS = Template("""\
History ${b}_ef(0);
History ${b}_es(0);
History ${b}_eo(0);
History ${b}_hold(0);
History ${b}_cap(0);
History ${b}_pk(0);
History ${b}_vel(0);
""")

COEFS = """\
x = (in1 + in2) * 0.5;

// Envelope coefficients. Every mstosamps() call is at top level (gen~ rule).
c_fa = exp(-1 / mstosamps(0.5));
c_fr = exp(-1 / mstosamps(15));
c_sa = exp(-1 / mstosamps(20));
c_sr = exp(-1 / mstosamps(100));
c_ea = exp(-1 / mstosamps(2));
c_er = exp(-1 / mstosamps(max(p_smooth, 1)));
c_holdsamps = mstosamps(max(p_hold, 5));
c_capsamps = ceil(mstosamps(5));
nyq = samplerate * 0.45;

// Low: 2-pole lowpass (TPT state-variable filter, Q 0.707).
lo_g = tan(pi * min(p_f_lo, nyq) / samplerate);
lo_k = 1.414;
lo_a1 = 1 / (1 + lo_g * (lo_g + lo_k));
lo_a2 = lo_g * lo_a1;
lo_a3 = lo_g * lo_a2;
lo_v3 = x - lo_s2;
lo_v1 = lo_a1 * lo_s1 + lo_a2 * lo_v3;
lo_v2 = lo_s2 + lo_a2 * lo_s1 + lo_a3 * lo_v3;
lo_s1 = 2 * lo_v1 - lo_s1;
lo_s2 = 2 * lo_v2 - lo_s2;
sig_lo = lo_v2;

// Mid: 2-pole bandpass, unity gain at the centre (Q 0.8).
mi_g = tan(pi * min(p_f_mi, nyq) / samplerate);
mi_k = 1.25;
mi_a1 = 1 / (1 + mi_g * (mi_g + mi_k));
mi_a2 = mi_g * mi_a1;
mi_a3 = mi_g * mi_a2;
mi_v3 = x - mi_s2;
mi_v1 = mi_a1 * mi_s1 + mi_a2 * mi_v3;
mi_v2 = mi_s2 + mi_a2 * mi_s1 + mi_a3 * mi_v3;
mi_s1 = 2 * mi_v1 - mi_s1;
mi_s2 = 2 * mi_v2 - mi_s2;
sig_mi = mi_k * mi_v1;

// High: 2-pole highpass (Q 0.707).
hi_g = tan(pi * min(p_f_hi, nyq) / samplerate);
hi_k = 1.414;
hi_a1 = 1 / (1 + hi_g * (hi_g + hi_k));
hi_a2 = hi_g * hi_a1;
hi_a3 = hi_g * hi_a2;
hi_v3 = x - hi_s2;
hi_v1 = hi_a1 * hi_s1 + hi_a2 * hi_v3;
hi_v2 = hi_s2 + hi_a2 * hi_s1 + hi_a3 * hi_v3;
hi_s1 = 2 * hi_v1 - hi_s1;
hi_s2 = 2 * hi_v2 - hi_s2;
sig_hi = x - hi_k * hi_v1 - hi_v2;
"""

BAND_BODY = Template("""\
// ---- ${b} detector: fast (0.5/15 ms) vs slow (20/100 ms) envelope.
${b}_lvl = abs(sig_${b});
${b}_ef = ${b}_lvl > ${b}_ef ? ${b}_lvl + (${b}_ef - ${b}_lvl) * c_fa : ${b}_lvl + (${b}_ef - ${b}_lvl) * c_fr;
${b}_es = ${b}_lvl > ${b}_es ? ${b}_lvl + (${b}_es - ${b}_lvl) * c_sa : ${b}_lvl + (${b}_es - ${b}_lvl) * c_sr;
${b}_fdb = atodb(max(${b}_ef, 0.000001));
${b}_sdb = atodb(max(${b}_es, 0.000001));
${b}_span = max(-p_gate_${b}, 1);
${b}_hold = max(${b}_hold - 1, 0);
${b}_trig = 0;
if (${b}_cap > 0) {
    ${b}_pk = max(${b}_pk, ${b}_ef);
    ${b}_cap = ${b}_cap - 1;
    if (${b}_cap <= 0) {
        ${b}_trig = 1;
        ${b}_vel = clamp((atodb(max(${b}_pk, 0.000001)) - p_gate_${b}) / ${b}_span, 0, 1);
    }
} else if (${b}_hold == 0 && ${b}_fdb > p_gate_${b} && ${b}_fdb - ${b}_sdb > p_sens_${b}) {
    ${b}_cap = c_capsamps;
    ${b}_pk = ${b}_ef;
    ${b}_hold = c_holdsamps;
}
${b}_tgt = clamp((${b}_fdb - p_gate_${b}) / ${b}_span, 0, 1);
${b}_eo = ${b}_tgt > ${b}_eo ? ${b}_tgt + (${b}_eo - ${b}_tgt) * c_ea : ${b}_tgt + (${b}_eo - ${b}_tgt) * c_er;
""")

FOOTER = """\
// ---- full-band level (no detector): -60..0 dB -> 0..1.
fu_lvl = abs(x);
fu_ef = fu_lvl > fu_ef ? fu_lvl + (fu_ef - fu_lvl) * c_fa : fu_lvl + (fu_ef - fu_lvl) * c_fr;
fu_tgt = clamp((atodb(max(fu_ef, 0.000001)) + 60) / 60, 0, 1);
fu_eo = fu_tgt > fu_eo ? fu_tgt + (fu_eo - fu_tgt) * c_ea : fu_tgt + (fu_eo - fu_tgt) * c_er;

out1 = lo_trig;
out2 = mi_trig;
out3 = hi_trig;
out4 = lo_vel;
out5 = mi_vel;
out6 = hi_vel;
out7 = lo_eo;
out8 = mi_eo;
out9 = hi_eo;
out10 = fu_eo;
"""


def detector_code():
    decls = "".join(BAND_DECLS.substitute(b=b) for b, _, _ in BANDS)
    bodies = "".join(BAND_BODY.substitute(b=b) for b, _, _ in BANDS)
    return HEADER + decls + "\n" + COEFS + "\n" + bodies + "\n" + FOOTER


# Formats OSC. JS numbers that happen to be whole (1.0) leave Max as ints; the engine accepts
# int or float arguments, so no pack is needed here.
ROUTER = """\
inlets = 1;
outlets = 1;

var ch = 1;
var sendEnv = 1;
var NAMES = { lo: "low", mi: "mid", hi: "high", fu: "full" };
var lastEnv = { lo: -1, mi: -1, hi: -1, fu: -1 };
var lastSent = { lo: 0, mi: 0, hi: 0, fu: 0 };

function addr(kind, band) {
    return "/lg/" + ch + "/" + kind + "/" + NAMES[band];
}

function anything() {
    var a = arrayfromargs(arguments);
    switch (messagename) {
    case "ch":
        ch = Math.max(1, Math.min(16, Math.round(a[0])));
        break;
    case "sendenv":
        sendEnv = a[0] ? 1 : 0;
        break;
    case "hit":
        outlet(0, addr("hit", a[0]), Math.max(0, Math.min(1, a[1])));
        break;
    case "test":
        outlet(0, addr("hit", "lo"), 1.0);
        outlet(0, addr("hit", "mi"), 1.0);
        outlet(0, addr("hit", "hi"), 1.0);
        break;
    case "env":
        if (!sendEnv) break;
        var band = a[0], v = a[1];
        var now = Date.now();
        // Send on change, plus a 250 ms heartbeat so a late-joining engine catches up.
        if (Math.abs(v - lastEnv[band]) > 0.004 || now - lastSent[band] > 250) {
            lastEnv[band] = v;
            lastSent[band] = now;
            outlet(0, addr("env", band), v);
        }
        break;
    }
}
"""


def lightgraph_send():
    p = Patch("audio", width=340)

    src = p.obj("plugin~")
    out = p.obj("plugout~")
    p.connect(src, 0, out, 0)
    p.connect(src, 1, out, 1)

    det = p.gen(detector_code())
    p.connect(src, 0, det, 0)
    p.connect(src, 1, det, 1)

    router = p.v8(ROUTER)
    udp = p.obj("udpsend 127.0.0.1 9100")
    p.connect(router, 0, udp, 0)

    # Hits: one bang per onset -> light that band's LED, then sample its held velocity.
    for i, (b, _, label) in enumerate(BANDS):
        edge = p.obj("edge~")
        p.connect(det, i, edge, 0)
        fire = p.obj("t b b")
        p.connect(edge, 0, fire, 0)
        led = p.ui("button", pres=[219 + 16 * i, 114, 13, 13])
        p.connect(fire, 1, led, 0)
        vel = p.obj("snapshot~")
        p.connect(det, 3 + i, vel, 0)
        p.connect(fire, 0, vel, 0)
        bind(p, vel, f"hit {b}", router)
        meter = p.ui("live.meter~", pres=[220 + 16 * i, 8, 12, 102])
        p.connect(det, 6 + i, meter, 0)
        p.comment(label[0], pres=[219 + 16 * i, 128, 14, 18])

    # Envelopes: polled at ~60 Hz by a metro (snapshot~'s own clock never fired in Live).
    poll = p.obj("metro 16")
    fan = p.obj("t b b b b")
    p.connect(poll, 0, fan, 0)
    for i, b in enumerate(["lo", "mi", "hi", "fu"]):
        snap = p.obj("snapshot~")
        p.connect(det, 6 + i, snap, 0)
        p.connect(fan, 3 - i, snap, 0)
        bind(p, snap, f"env {b}", router)

    # Detector controls: Sens on the top row, Gate below, one column per band.
    sens_defaults = {"lo": 8, "mi": 6, "hi": 6}
    gate_defaults = {"lo": -40, "mi": -45, "hi": -50}
    controls = []
    for i, (b, _, label) in enumerate(BANDS):
        sens = p.param("live.dial", f"{label} Sens", [8 + 50 * i, 6, 50, 48], vmin=1, vmax=24,
                       initial=sens_defaults[b], unit="db", shortname=f"{label} Sens",
                       info=f"{label} band: how far the fast envelope must jump above the slow one "
                            "to count as a hit. Lower catches more, higher only the big hits.")
        gate = p.param("live.dial", f"{label} Gate", [8 + 50 * i, 58, 50, 48], vmin=-70, vmax=-6,
                       initial=gate_defaults[b], unit="db", shortname=f"{label} Gate",
                       info=f"{label} band: ignore anything quieter than this. Also the 0 point of "
                            "this band's velocity and envelope.")
        bind(p, sens, f"p_sens_{b}", det)
        bind(p, gate, f"p_gate_{b}", det)
        controls += [sens, gate]

    hold = p.param("live.dial", "Hold", [160, 6, 50, 48], vmin=10, vmax=500, initial=80, unit="ms",
                   info="Minimum time between hits in one band, so one drum hit doesn't fire twice.")
    smooth = p.param("live.dial", "Smooth", [160, 58, 50, 48], vmin=10, vmax=1000, initial=150,
                     unit="ms", info="Release time of the continuous levels sent on /lg/<ch>/env/*.")
    bind(p, hold, "p_hold", det)
    bind(p, smooth, "p_smooth", det)

    p.comment("Env", pres=[8, 112, 30, 18])
    sendenv = p.param("live.toggle", "Send Env", [12, 130, 15, 15], initial=1,
                      info="Also stream the band levels on /lg/<ch>/env/* (about 60 messages/s each).")
    bind(p, sendenv, "sendenv", router)

    test = p.param("live.text", "Test", [40, 130, 44, 15], mode=0, text="Test", texton="Test",
                   info="Send a full-velocity hit in every band, to check the engine is listening.")
    testmsg = p.msg("test")
    p.connect(test, 0, testmsg, 0)
    p.connect(testmsg, 0, router, 0)

    p.comment("OSC ch", pres=[276, 6, 50, 18])
    chan = p.param("live.numbox", "Channel", [280, 24, 36, 15], vmin=1, vmax=16, initial=1,
                   unit="int", info="The <ch> in /lg/<ch>/...: match it on the engine's Ableton node.")
    bind(p, chan, "ch", router)

    p.comment("Port", pres=[276, 44, 40, 18])
    # Float parameter shown as an int: Live caps int parameters at 256 steps.
    port = p.param("live.numbox", "Port", [280, 62, 48, 15], vmin=1024, vmax=65535, initial=9100,
                   unit="int", ptype="float",
                   info="UDP port on 127.0.0.1 that the Lightgraph engine listens on (default 9100).")
    port_int = p.obj("i")
    p.connect(port, 0, port_int, 0)
    bind(p, port_int, "port", udp)

    p.comment("/lg/<ch>/hit|env  ->  127.0.0.1", pres=[96, 148, 240, 18])

    init_on_load(p, [chan, port, *controls, hold, smooth, sendenv, poll])
    return p


def devices():
    return {"Lightgraph Send": lightgraph_send()}
