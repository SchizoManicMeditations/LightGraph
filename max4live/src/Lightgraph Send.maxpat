{
 "patcher": {
  "fileversion": 1,
  "appversion": {
   "major": 9,
   "minor": 0,
   "revision": 0,
   "architecture": "x64",
   "modernui": 1
  },
  "classnamespace": "box",
  "rect": [
   100.0,
   100.0,
   1000.0,
   700.0
  ],
  "openrect": [
   0.0,
   0.0,
   340.0,
   169.0
  ],
  "openinpresentation": 1,
  "default_fontsize": 10.0,
  "default_fontface": 0,
  "default_fontname": "Arial Bold",
  "gridonopen": 1,
  "gridsize": [
   8.0,
   8.0
  ],
  "devicewidth": 340.0,
  "boxes": [
   {
    "box": {
     "maxclass": "newobj",
     "text": "plugin~",
     "id": "obj-1",
     "numinlets": 2,
     "numoutlets": 2,
     "outlettype": [
      "signal",
      "signal"
     ],
     "patching_rect": [
      20.0,
      20.0,
      56.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "plugout~",
     "id": "obj-2",
     "numinlets": 2,
     "numoutlets": 2,
     "outlettype": [
      "signal",
      "signal"
     ],
     "patching_rect": [
      20.0,
      67.0,
      62.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "gen~",
     "patcher": {
      "fileversion": 1,
      "appversion": {
       "major": 9,
       "minor": 0,
       "revision": 0,
       "architecture": "x64",
       "modernui": 1
      },
      "classnamespace": "dsp.gen",
      "rect": [
       100.0,
       100.0,
       600.0,
       450.0
      ],
      "boxes": [
       {
        "box": {
         "id": "obj-codebox",
         "maxclass": "codebox",
         "code": "Param p_sens_lo(8);\nParam p_sens_mi(6);\nParam p_sens_hi(6);\nParam p_gate_lo(-40);\nParam p_gate_mi(-45);\nParam p_gate_hi(-50);\nParam p_hold(80);\nParam p_smooth(150);\nParam p_f_lo(150);\nParam p_f_mi(1500);\nParam p_f_hi(7000);\n\nHistory lo_s1(0);\nHistory lo_s2(0);\nHistory mi_s1(0);\nHistory mi_s2(0);\nHistory hi_s1(0);\nHistory hi_s2(0);\nHistory fu_ef(0);\nHistory fu_eo(0);\nHistory lo_ef(0);\nHistory lo_es(0);\nHistory lo_eo(0);\nHistory lo_hold(0);\nHistory lo_cap(0);\nHistory lo_pk(0);\nHistory lo_vel(0);\nHistory mi_ef(0);\nHistory mi_es(0);\nHistory mi_eo(0);\nHistory mi_hold(0);\nHistory mi_cap(0);\nHistory mi_pk(0);\nHistory mi_vel(0);\nHistory hi_ef(0);\nHistory hi_es(0);\nHistory hi_eo(0);\nHistory hi_hold(0);\nHistory hi_cap(0);\nHistory hi_pk(0);\nHistory hi_vel(0);\n\nx = (in1 + in2) * 0.5;\n\n// Envelope coefficients. Every mstosamps() call is at top level (gen~ rule).\nc_fa = exp(-1 / mstosamps(0.5));\nc_fr = exp(-1 / mstosamps(15));\nc_sa = exp(-1 / mstosamps(20));\nc_sr = exp(-1 / mstosamps(100));\nc_ea = exp(-1 / mstosamps(2));\nc_er = exp(-1 / mstosamps(max(p_smooth, 1)));\nc_holdsamps = mstosamps(max(p_hold, 5));\nc_capsamps = ceil(mstosamps(5));\nnyq = samplerate * 0.45;\n\n// Low: 2-pole lowpass (TPT state-variable filter, Q 0.707).\nlo_g = tan(pi * min(p_f_lo, nyq) / samplerate);\nlo_k = 1.414;\nlo_a1 = 1 / (1 + lo_g * (lo_g + lo_k));\nlo_a2 = lo_g * lo_a1;\nlo_a3 = lo_g * lo_a2;\nlo_v3 = x - lo_s2;\nlo_v1 = lo_a1 * lo_s1 + lo_a2 * lo_v3;\nlo_v2 = lo_s2 + lo_a2 * lo_s1 + lo_a3 * lo_v3;\nlo_s1 = 2 * lo_v1 - lo_s1;\nlo_s2 = 2 * lo_v2 - lo_s2;\nsig_lo = lo_v2;\n\n// Mid: 2-pole bandpass, unity gain at the centre (Q 0.8).\nmi_g = tan(pi * min(p_f_mi, nyq) / samplerate);\nmi_k = 1.25;\nmi_a1 = 1 / (1 + mi_g * (mi_g + mi_k));\nmi_a2 = mi_g * mi_a1;\nmi_a3 = mi_g * mi_a2;\nmi_v3 = x - mi_s2;\nmi_v1 = mi_a1 * mi_s1 + mi_a2 * mi_v3;\nmi_v2 = mi_s2 + mi_a2 * mi_s1 + mi_a3 * mi_v3;\nmi_s1 = 2 * mi_v1 - mi_s1;\nmi_s2 = 2 * mi_v2 - mi_s2;\nsig_mi = mi_k * mi_v1;\n\n// High: 2-pole highpass (Q 0.707).\nhi_g = tan(pi * min(p_f_hi, nyq) / samplerate);\nhi_k = 1.414;\nhi_a1 = 1 / (1 + hi_g * (hi_g + hi_k));\nhi_a2 = hi_g * hi_a1;\nhi_a3 = hi_g * hi_a2;\nhi_v3 = x - hi_s2;\nhi_v1 = hi_a1 * hi_s1 + hi_a2 * hi_v3;\nhi_v2 = hi_s2 + hi_a2 * hi_s1 + hi_a3 * hi_v3;\nhi_s1 = 2 * hi_v1 - hi_s1;\nhi_s2 = 2 * hi_v2 - hi_s2;\nsig_hi = x - hi_k * hi_v1 - hi_v2;\n\n// ---- lo detector: fast (0.5/15 ms) vs slow (20/100 ms) envelope.\nlo_lvl = abs(sig_lo);\nlo_ef = lo_lvl > lo_ef ? lo_lvl + (lo_ef - lo_lvl) * c_fa : lo_lvl + (lo_ef - lo_lvl) * c_fr;\nlo_es = lo_lvl > lo_es ? lo_lvl + (lo_es - lo_lvl) * c_sa : lo_lvl + (lo_es - lo_lvl) * c_sr;\nlo_fdb = atodb(max(lo_ef, 0.000001));\nlo_sdb = atodb(max(lo_es, 0.000001));\nlo_span = max(-p_gate_lo, 1);\nlo_hold = max(lo_hold - 1, 0);\nlo_trig = 0;\nif (lo_cap > 0) {\n    lo_pk = max(lo_pk, lo_ef);\n    lo_cap = lo_cap - 1;\n    if (lo_cap <= 0) {\n        lo_trig = 1;\n        lo_vel = clamp((atodb(max(lo_pk, 0.000001)) - p_gate_lo) / lo_span, 0, 1);\n    }\n} else if (lo_hold == 0 && lo_fdb > p_gate_lo && lo_fdb - lo_sdb > p_sens_lo) {\n    lo_cap = c_capsamps;\n    lo_pk = lo_ef;\n    lo_hold = c_holdsamps;\n}\nlo_tgt = clamp((lo_fdb - p_gate_lo) / lo_span, 0, 1);\nlo_eo = lo_tgt > lo_eo ? lo_tgt + (lo_eo - lo_tgt) * c_ea : lo_tgt + (lo_eo - lo_tgt) * c_er;\n// ---- mi detector: fast (0.5/15 ms) vs slow (20/100 ms) envelope.\nmi_lvl = abs(sig_mi);\nmi_ef = mi_lvl > mi_ef ? mi_lvl + (mi_ef - mi_lvl) * c_fa : mi_lvl + (mi_ef - mi_lvl) * c_fr;\nmi_es = mi_lvl > mi_es ? mi_lvl + (mi_es - mi_lvl) * c_sa : mi_lvl + (mi_es - mi_lvl) * c_sr;\nmi_fdb = atodb(max(mi_ef, 0.000001));\nmi_sdb = atodb(max(mi_es, 0.000001));\nmi_span = max(-p_gate_mi, 1);\nmi_hold = max(mi_hold - 1, 0);\nmi_trig = 0;\nif (mi_cap > 0) {\n    mi_pk = max(mi_pk, mi_ef);\n    mi_cap = mi_cap - 1;\n    if (mi_cap <= 0) {\n        mi_trig = 1;\n        mi_vel = clamp((atodb(max(mi_pk, 0.000001)) - p_gate_mi) / mi_span, 0, 1);\n    }\n} else if (mi_hold == 0 && mi_fdb > p_gate_mi && mi_fdb - mi_sdb > p_sens_mi) {\n    mi_cap = c_capsamps;\n    mi_pk = mi_ef;\n    mi_hold = c_holdsamps;\n}\nmi_tgt = clamp((mi_fdb - p_gate_mi) / mi_span, 0, 1);\nmi_eo = mi_tgt > mi_eo ? mi_tgt + (mi_eo - mi_tgt) * c_ea : mi_tgt + (mi_eo - mi_tgt) * c_er;\n// ---- hi detector: fast (0.5/15 ms) vs slow (20/100 ms) envelope.\nhi_lvl = abs(sig_hi);\nhi_ef = hi_lvl > hi_ef ? hi_lvl + (hi_ef - hi_lvl) * c_fa : hi_lvl + (hi_ef - hi_lvl) * c_fr;\nhi_es = hi_lvl > hi_es ? hi_lvl + (hi_es - hi_lvl) * c_sa : hi_lvl + (hi_es - hi_lvl) * c_sr;\nhi_fdb = atodb(max(hi_ef, 0.000001));\nhi_sdb = atodb(max(hi_es, 0.000001));\nhi_span = max(-p_gate_hi, 1);\nhi_hold = max(hi_hold - 1, 0);\nhi_trig = 0;\nif (hi_cap > 0) {\n    hi_pk = max(hi_pk, hi_ef);\n    hi_cap = hi_cap - 1;\n    if (hi_cap <= 0) {\n        hi_trig = 1;\n        hi_vel = clamp((atodb(max(hi_pk, 0.000001)) - p_gate_hi) / hi_span, 0, 1);\n    }\n} else if (hi_hold == 0 && hi_fdb > p_gate_hi && hi_fdb - hi_sdb > p_sens_hi) {\n    hi_cap = c_capsamps;\n    hi_pk = hi_ef;\n    hi_hold = c_holdsamps;\n}\nhi_tgt = clamp((hi_fdb - p_gate_hi) / hi_span, 0, 1);\nhi_eo = hi_tgt > hi_eo ? hi_tgt + (hi_eo - hi_tgt) * c_ea : hi_tgt + (hi_eo - hi_tgt) * c_er;\n\n// ---- full-band level (no detector): -60..0 dB -> 0..1.\nfu_lvl = abs(x);\nfu_ef = fu_lvl > fu_ef ? fu_lvl + (fu_ef - fu_lvl) * c_fa : fu_lvl + (fu_ef - fu_lvl) * c_fr;\nfu_tgt = clamp((atodb(max(fu_ef, 0.000001)) + 60) / 60, 0, 1);\nfu_eo = fu_tgt > fu_eo ? fu_tgt + (fu_eo - fu_tgt) * c_ea : fu_tgt + (fu_eo - fu_tgt) * c_er;\n\nout1 = lo_trig;\nout2 = mi_trig;\nout3 = hi_trig;\nout4 = lo_vel;\nout5 = mi_vel;\nout6 = hi_vel;\nout7 = lo_eo;\nout8 = mi_eo;\nout9 = hi_eo;\nout10 = fu_eo;\n",
         "fontface": 0,
         "fontname": "<Monospaced>",
         "fontsize": 12.0,
         "numinlets": 2,
         "numoutlets": 10,
         "outlettype": [
          "",
          "",
          "",
          "",
          "",
          "",
          "",
          "",
          "",
          ""
         ],
         "patching_rect": [
          20.0,
          60.0,
          500.0,
          300.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-in1",
         "maxclass": "newobj",
         "text": "in 1",
         "numinlets": 0,
         "numoutlets": 1,
         "outlettype": [
          ""
         ],
         "patching_rect": [
          20.0,
          20.0,
          30.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-in2",
         "maxclass": "newobj",
         "text": "in 2",
         "numinlets": 0,
         "numoutlets": 1,
         "outlettype": [
          ""
         ],
         "patching_rect": [
          80.0,
          20.0,
          30.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out1",
         "maxclass": "newobj",
         "text": "out 1",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          20.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out2",
         "maxclass": "newobj",
         "text": "out 2",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          80.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out3",
         "maxclass": "newobj",
         "text": "out 3",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          140.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out4",
         "maxclass": "newobj",
         "text": "out 4",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          200.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out5",
         "maxclass": "newobj",
         "text": "out 5",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          260.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out6",
         "maxclass": "newobj",
         "text": "out 6",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          320.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out7",
         "maxclass": "newobj",
         "text": "out 7",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          380.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out8",
         "maxclass": "newobj",
         "text": "out 8",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          440.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out9",
         "maxclass": "newobj",
         "text": "out 9",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          500.0,
          380.0,
          37.0,
          22.0
         ]
        }
       },
       {
        "box": {
         "id": "obj-out10",
         "maxclass": "newobj",
         "text": "out 10",
         "numinlets": 1,
         "numoutlets": 0,
         "patching_rect": [
          560.0,
          380.0,
          37.0,
          22.0
         ]
        }
       }
      ],
      "lines": [
       {
        "patchline": {
         "source": [
          "obj-in1",
          0
         ],
         "destination": [
          "obj-codebox",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-in2",
          0
         ],
         "destination": [
          "obj-codebox",
          1
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          0
         ],
         "destination": [
          "obj-out1",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          1
         ],
         "destination": [
          "obj-out2",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          2
         ],
         "destination": [
          "obj-out3",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          3
         ],
         "destination": [
          "obj-out4",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          4
         ],
         "destination": [
          "obj-out5",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          5
         ],
         "destination": [
          "obj-out6",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          6
         ],
         "destination": [
          "obj-out7",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          7
         ],
         "destination": [
          "obj-out8",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          8
         ],
         "destination": [
          "obj-out9",
          0
         ]
        }
       },
       {
        "patchline": {
         "source": [
          "obj-codebox",
          9
         ],
         "destination": [
          "obj-out10",
          0
         ]
        }
       }
      ]
     },
     "id": "obj-3",
     "numinlets": 2,
     "numoutlets": 10,
     "outlettype": [
      "signal",
      "signal",
      "signal",
      "signal",
      "signal",
      "signal",
      "signal",
      "signal",
      "signal",
      "signal"
     ],
     "patching_rect": [
      20.0,
      234.0,
      120,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "v8.codebox",
     "code": "inlets = 1;\noutlets = 1;\n\nvar ch = 1;\nvar sendEnv = 1;\nvar NAMES = { lo: \"low\", mi: \"mid\", hi: \"high\", fu: \"full\" };\nvar lastEnv = { lo: -1, mi: -1, hi: -1, fu: -1 };\nvar lastSent = { lo: 0, mi: 0, hi: 0, fu: 0 };\n\nfunction addr(kind, band) {\n    return \"/lg/\" + ch + \"/\" + kind + \"/\" + NAMES[band];\n}\n\nfunction anything() {\n    var a = arrayfromargs(arguments);\n    switch (messagename) {\n    case \"ch\":\n        ch = Math.max(1, Math.min(16, Math.round(a[0])));\n        break;\n    case \"sendenv\":\n        sendEnv = a[0] ? 1 : 0;\n        break;\n    case \"hit\":\n        outlet(0, addr(\"hit\", a[0]), Math.max(0, Math.min(1, a[1])));\n        break;\n    case \"test\":\n        outlet(0, addr(\"hit\", \"lo\"), 1.0);\n        outlet(0, addr(\"hit\", \"mi\"), 1.0);\n        outlet(0, addr(\"hit\", \"hi\"), 1.0);\n        break;\n    case \"env\":\n        if (!sendEnv) break;\n        var band = a[0], v = a[1];\n        var now = Date.now();\n        // Send on change, plus a 250 ms heartbeat so a late-joining engine catches up.\n        if (Math.abs(v - lastEnv[band]) > 0.004 || now - lastSent[band] > 250) {\n            lastEnv[band] = v;\n            lastSent[band] = now;\n            outlet(0, addr(\"env\", band), v);\n        }\n        break;\n    }\n}\n",
     "filename": "none",
     "fontface": 0,
     "fontname": "<Monospaced>",
     "fontsize": 12.0,
     "saved_object_attributes": {
      "parameter_enable": 0
     },
     "id": "obj-4",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      20.0,
      549.0,
      400,
      600
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "udpsend 127.0.0.1 9100",
     "id": "obj-5",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      20.0,
      1174.0,
      146.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "edge~",
     "id": "obj-6",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "bang",
      "bang"
     ],
     "patching_rect": [
      20.0,
      281.0,
      44.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "t b b",
     "id": "obj-7",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "bang",
      "bang"
     ],
     "patching_rect": [
      20.0,
      408.0,
      44.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "button",
     "presentation": 1,
     "presentation_rect": [
      219.0,
      114.0,
      13.0,
      13.0
     ],
     "id": "obj-8",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      "bang"
     ],
     "patching_rect": [
      20.0,
      455.0,
      13,
      13
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-9",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      53.0,
      455.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend hit lo",
     "id": "obj-10",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      20.0,
      502.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.meter~",
     "presentation": 1,
     "presentation_rect": [
      220.0,
      8.0,
      12.0,
      102.0
     ],
     "id": "obj-11",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      "list"
     ],
     "patching_rect": [
      84.0,
      281.0,
      12,
      102
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "L",
     "presentation": 1,
     "presentation_rect": [
      219.0,
      128.0,
      14.0,
      18.0
     ],
     "id": "obj-12",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      96.0,
      20.0,
      40.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "edge~",
     "id": "obj-13",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "bang",
      "bang"
     ],
     "patching_rect": [
      116.0,
      281.0,
      44.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "t b b",
     "id": "obj-14",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "bang",
      "bang"
     ],
     "patching_rect": [
      84.0,
      408.0,
      44.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "button",
     "presentation": 1,
     "presentation_rect": [
      235.0,
      114.0,
      13.0,
      13.0
     ],
     "id": "obj-15",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      "bang"
     ],
     "patching_rect": [
      141.0,
      455.0,
      13,
      13
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-16",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      174.0,
      455.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend hit mi",
     "id": "obj-17",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      138.0,
      502.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.meter~",
     "presentation": 1,
     "presentation_rect": [
      236.0,
      8.0,
      12.0,
      102.0
     ],
     "id": "obj-18",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      "list"
     ],
     "patching_rect": [
      180.0,
      281.0,
      12,
      102
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "M",
     "presentation": 1,
     "presentation_rect": [
      235.0,
      128.0,
      14.0,
      18.0
     ],
     "id": "obj-19",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      156.0,
      20.0,
      40.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "edge~",
     "id": "obj-20",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "bang",
      "bang"
     ],
     "patching_rect": [
      212.0,
      281.0,
      44.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "t b b",
     "id": "obj-21",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "bang",
      "bang"
     ],
     "patching_rect": [
      148.0,
      408.0,
      44.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "button",
     "presentation": 1,
     "presentation_rect": [
      251.0,
      114.0,
      13.0,
      13.0
     ],
     "id": "obj-22",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      "bang"
     ],
     "patching_rect": [
      262.0,
      455.0,
      13,
      13
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-23",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      295.0,
      455.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend hit hi",
     "id": "obj-24",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      256.0,
      502.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.meter~",
     "presentation": 1,
     "presentation_rect": [
      252.0,
      8.0,
      12.0,
      102.0
     ],
     "id": "obj-25",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      "list"
     ],
     "patching_rect": [
      276.0,
      281.0,
      12,
      102
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "H",
     "presentation": 1,
     "presentation_rect": [
      251.0,
      128.0,
      14.0,
      18.0
     ],
     "id": "obj-26",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      216.0,
      20.0,
      40.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "metro 16",
     "id": "obj-27",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "bang"
     ],
     "patching_rect": [
      20.0,
      114.0,
      62.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "t b b b b",
     "id": "obj-28",
     "numinlets": 1,
     "numoutlets": 4,
     "outlettype": [
      "bang",
      "bang",
      "bang",
      "bang"
     ],
     "patching_rect": [
      20.0,
      187.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-29",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      308.0,
      281.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend env lo",
     "id": "obj-30",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      212.0,
      408.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-31",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      396.0,
      281.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend env mi",
     "id": "obj-32",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      330.0,
      408.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-33",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      484.0,
      281.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend env hi",
     "id": "obj-34",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      448.0,
      408.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "snapshot~",
     "id": "obj-35",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "float"
     ],
     "patching_rect": [
      572.0,
      281.0,
      68.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend env fu",
     "id": "obj-36",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      566.0,
      408.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "Low Sens",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Low Sens",
       "parameter_shortname": "Low Sens",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": 1.0,
       "parameter_mmax": 24.0,
       "parameter_unitstyle": 4,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        8
       ]
      }
     },
     "annotation": "Low band: how far the fast envelope must jump above the slow one to count as a hit. Lower catches more, higher only the big hits.",
     "presentation": 1,
     "presentation_rect": [
      8.0,
      6.0,
      50.0,
      48.0
     ],
     "id": "obj-37",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      102.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "Low Gate",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Low Gate",
       "parameter_shortname": "Low Gate",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": -70.0,
       "parameter_mmax": -6.0,
       "parameter_unitstyle": 4,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        -40
       ]
      }
     },
     "annotation": "Low band: ignore anything quieter than this. Also the 0 point of this band's velocity and envelope.",
     "presentation": 1,
     "presentation_rect": [
      8.0,
      58.0,
      50.0,
      48.0
     ],
     "id": "obj-38",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      172.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_sens_lo",
     "id": "obj-39",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      108.0,
      187.0,
      116.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_gate_lo",
     "id": "obj-40",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      244.0,
      187.0,
      116.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "Mid Sens",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Mid Sens",
       "parameter_shortname": "Mid Sens",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": 1.0,
       "parameter_mmax": 24.0,
       "parameter_unitstyle": 4,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        6
       ]
      }
     },
     "annotation": "Mid band: how far the fast envelope must jump above the slow one to count as a hit. Lower catches more, higher only the big hits.",
     "presentation": 1,
     "presentation_rect": [
      58.0,
      6.0,
      50.0,
      48.0
     ],
     "id": "obj-41",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      242.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "Mid Gate",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Mid Gate",
       "parameter_shortname": "Mid Gate",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": -70.0,
       "parameter_mmax": -6.0,
       "parameter_unitstyle": 4,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        -45
       ]
      }
     },
     "annotation": "Mid band: ignore anything quieter than this. Also the 0 point of this band's velocity and envelope.",
     "presentation": 1,
     "presentation_rect": [
      58.0,
      58.0,
      50.0,
      48.0
     ],
     "id": "obj-42",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      312.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_sens_mi",
     "id": "obj-43",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      380.0,
      187.0,
      116.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_gate_mi",
     "id": "obj-44",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      516.0,
      187.0,
      116.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "High Sens",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "High Sens",
       "parameter_shortname": "High Sens",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": 1.0,
       "parameter_mmax": 24.0,
       "parameter_unitstyle": 4,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        6
       ]
      }
     },
     "annotation": "High band: how far the fast envelope must jump above the slow one to count as a hit. Lower catches more, higher only the big hits.",
     "presentation": 1,
     "presentation_rect": [
      108.0,
      6.0,
      50.0,
      48.0
     ],
     "id": "obj-45",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      382.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "High Gate",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "High Gate",
       "parameter_shortname": "High Gate",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": -70.0,
       "parameter_mmax": -6.0,
       "parameter_unitstyle": 4,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        -50
       ]
      }
     },
     "annotation": "High band: ignore anything quieter than this. Also the 0 point of this band's velocity and envelope.",
     "presentation": 1,
     "presentation_rect": [
      108.0,
      58.0,
      50.0,
      48.0
     ],
     "id": "obj-46",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      452.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_sens_hi",
     "id": "obj-47",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      652.0,
      187.0,
      116.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_gate_hi",
     "id": "obj-48",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      788.0,
      187.0,
      116.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "Hold",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Hold",
       "parameter_shortname": "Hold",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": 10.0,
       "parameter_mmax": 500.0,
       "parameter_unitstyle": 2,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        80
       ]
      }
     },
     "annotation": "Minimum time between hits in one band, so one drum hit doesn't fire twice.",
     "presentation": 1,
     "presentation_rect": [
      160.0,
      6.0,
      50.0,
      48.0
     ],
     "id": "obj-49",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      522.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.dial",
     "parameter_enable": 1,
     "varname": "Smooth",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Smooth",
       "parameter_shortname": "Smooth",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": 10.0,
       "parameter_mmax": 1000.0,
       "parameter_unitstyle": 2,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        150
       ]
      }
     },
     "annotation": "Release time of the continuous levels sent on /lg/<ch>/env/*.",
     "presentation": 1,
     "presentation_rect": [
      160.0,
      58.0,
      50.0,
      48.0
     ],
     "id": "obj-50",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      592.0,
      114.0,
      50,
      48
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_hold",
     "id": "obj-51",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      924.0,
      187.0,
      98.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend p_smooth",
     "id": "obj-52",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      1042.0,
      187.0,
      110.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "Env",
     "presentation": 1,
     "presentation_rect": [
      8.0,
      112.0,
      30.0,
      18.0
     ],
     "id": "obj-53",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      276.0,
      20.0,
      40.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.toggle",
     "parameter_enable": 1,
     "varname": "Send Env",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Send Env",
       "parameter_shortname": "Send Env",
       "parameter_type": 2,
       "parameter_linknames": 1,
       "parameter_enum": [
        "off",
        "on"
       ],
       "parameter_mmax": 1.0,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        1
       ]
      }
     },
     "annotation": "Also stream the band levels on /lg/<ch>/env/* (about 60 messages/s each).",
     "presentation": 1,
     "presentation_rect": [
      12.0,
      130.0,
      15.0,
      15.0
     ],
     "id": "obj-54",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      662.0,
      114.0,
      15,
      15
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend sendenv",
     "id": "obj-55",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      1172.0,
      187.0,
      104.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.text",
     "parameter_enable": 1,
     "varname": "Test",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Test",
       "parameter_shortname": "Test",
       "parameter_type": 2,
       "parameter_linknames": 1,
       "parameter_enum": [
        "off",
        "on"
       ],
       "parameter_mmax": 1.0,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        0
       ]
      }
     },
     "mode": 0,
     "text": "Test",
     "texton": "Test",
     "annotation": "Send a full-velocity hit in every band, to check the engine is listening.",
     "presentation": 1,
     "presentation_rect": [
      40.0,
      130.0,
      44.0,
      15.0
     ],
     "id": "obj-56",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      ""
     ],
     "patching_rect": [
      336.0,
      20.0,
      44,
      15
     ]
    }
   },
   {
    "box": {
     "maxclass": "message",
     "text": "test",
     "id": "obj-57",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      102.0,
      67.0,
      40.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "OSC ch",
     "presentation": 1,
     "presentation_rect": [
      276.0,
      6.0,
      50.0,
      18.0
     ],
     "id": "obj-58",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      400.0,
      20.0,
      50.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.numbox",
     "parameter_enable": 1,
     "varname": "Channel",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Channel",
       "parameter_shortname": "Channel",
       "parameter_type": 1,
       "parameter_linknames": 1,
       "parameter_mmin": 1.0,
       "parameter_mmax": 16.0,
       "parameter_unitstyle": 0,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        1
       ]
      }
     },
     "annotation": "The <ch> in /lg/<ch>/...: match it on the engine's Ableton node.",
     "presentation": 1,
     "presentation_rect": [
      280.0,
      24.0,
      36.0,
      15.0
     ],
     "id": "obj-59",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      697.0,
      114.0,
      36,
      15
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend ch",
     "id": "obj-60",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      1296.0,
      187.0,
      74.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "Port",
     "presentation": 1,
     "presentation_rect": [
      276.0,
      44.0,
      40.0,
      18.0
     ],
     "id": "obj-61",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      470.0,
      20.0,
      40.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "live.numbox",
     "parameter_enable": 1,
     "varname": "Port",
     "saved_attribute_attributes": {
      "valueof": {
       "parameter_longname": "Port",
       "parameter_shortname": "Port",
       "parameter_type": 0,
       "parameter_linknames": 1,
       "parameter_mmin": 1024.0,
       "parameter_mmax": 65535.0,
       "parameter_unitstyle": 0,
       "parameter_initial_enable": 1,
       "parameter_initial": [
        9100
       ]
      }
     },
     "annotation": "UDP port on 127.0.0.1 that the Lightgraph engine listens on (default 9100).",
     "presentation": 1,
     "presentation_rect": [
      280.0,
      62.0,
      48.0,
      15.0
     ],
     "id": "obj-62",
     "numinlets": 1,
     "numoutlets": 2,
     "outlettype": [
      "",
      "float"
     ],
     "patching_rect": [
      753.0,
      114.0,
      48,
      15
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "i",
     "id": "obj-63",
     "numinlets": 2,
     "numoutlets": 1,
     "outlettype": [
      "int"
     ],
     "patching_rect": [
      1390.0,
      187.0,
      40.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "prepend port",
     "id": "obj-64",
     "numinlets": 1,
     "numoutlets": 1,
     "outlettype": [
      ""
     ],
     "patching_rect": [
      160.0,
      234.0,
      86.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "comment",
     "text": "/lg/<ch>/hit|env  ->  127.0.0.1",
     "presentation": 1,
     "presentation_rect": [
      96.0,
      148.0,
      240.0,
      18.0
     ],
     "id": "obj-65",
     "numinlets": 1,
     "numoutlets": 0,
     "patching_rect": [
      530.0,
      20.0,
      200.0,
      20
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "live.thisdevice",
     "id": "obj-66",
     "numinlets": 1,
     "numoutlets": 3,
     "outlettype": [
      "bang",
      "int",
      "int"
     ],
     "patching_rect": [
      750.0,
      20.0,
      104.0,
      22
     ]
    }
   },
   {
    "box": {
     "maxclass": "newobj",
     "text": "t b b b b b b b b b b b b",
     "id": "obj-67",
     "numinlets": 1,
     "numoutlets": 12,
     "outlettype": [
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang",
      "bang"
     ],
     "patching_rect": [
      162.0,
      67.0,
      164.0,
      22
     ]
    }
   }
  ],
  "lines": [
   {
    "patchline": {
     "source": [
      "obj-1",
      0
     ],
     "destination": [
      "obj-2",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-1",
      1
     ],
     "destination": [
      "obj-2",
      1
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-1",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-1",
      1
     ],
     "destination": [
      "obj-3",
      1
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-4",
      0
     ],
     "destination": [
      "obj-5",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      0
     ],
     "destination": [
      "obj-6",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-6",
      0
     ],
     "destination": [
      "obj-7",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-7",
      1
     ],
     "destination": [
      "obj-8",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      3
     ],
     "destination": [
      "obj-9",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-7",
      0
     ],
     "destination": [
      "obj-9",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-9",
      0
     ],
     "destination": [
      "obj-10",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-10",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      6
     ],
     "destination": [
      "obj-11",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      1
     ],
     "destination": [
      "obj-13",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-13",
      0
     ],
     "destination": [
      "obj-14",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-14",
      1
     ],
     "destination": [
      "obj-15",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      4
     ],
     "destination": [
      "obj-16",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-14",
      0
     ],
     "destination": [
      "obj-16",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-16",
      0
     ],
     "destination": [
      "obj-17",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-17",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      7
     ],
     "destination": [
      "obj-18",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      2
     ],
     "destination": [
      "obj-20",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-20",
      0
     ],
     "destination": [
      "obj-21",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-21",
      1
     ],
     "destination": [
      "obj-22",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      5
     ],
     "destination": [
      "obj-23",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-21",
      0
     ],
     "destination": [
      "obj-23",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-23",
      0
     ],
     "destination": [
      "obj-24",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-24",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      8
     ],
     "destination": [
      "obj-25",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-27",
      0
     ],
     "destination": [
      "obj-28",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      6
     ],
     "destination": [
      "obj-29",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-28",
      3
     ],
     "destination": [
      "obj-29",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-29",
      0
     ],
     "destination": [
      "obj-30",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-30",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      7
     ],
     "destination": [
      "obj-31",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-28",
      2
     ],
     "destination": [
      "obj-31",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-31",
      0
     ],
     "destination": [
      "obj-32",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-32",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      8
     ],
     "destination": [
      "obj-33",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-28",
      1
     ],
     "destination": [
      "obj-33",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-33",
      0
     ],
     "destination": [
      "obj-34",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-34",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-3",
      9
     ],
     "destination": [
      "obj-35",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-28",
      0
     ],
     "destination": [
      "obj-35",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-35",
      0
     ],
     "destination": [
      "obj-36",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-36",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-37",
      0
     ],
     "destination": [
      "obj-39",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-39",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-38",
      0
     ],
     "destination": [
      "obj-40",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-40",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-41",
      0
     ],
     "destination": [
      "obj-43",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-43",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-42",
      0
     ],
     "destination": [
      "obj-44",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-44",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-45",
      0
     ],
     "destination": [
      "obj-47",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-47",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-46",
      0
     ],
     "destination": [
      "obj-48",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-48",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-49",
      0
     ],
     "destination": [
      "obj-51",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-51",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-50",
      0
     ],
     "destination": [
      "obj-52",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-52",
      0
     ],
     "destination": [
      "obj-3",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-54",
      0
     ],
     "destination": [
      "obj-55",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-55",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-56",
      0
     ],
     "destination": [
      "obj-57",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-57",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-59",
      0
     ],
     "destination": [
      "obj-60",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-60",
      0
     ],
     "destination": [
      "obj-4",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-62",
      0
     ],
     "destination": [
      "obj-63",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-63",
      0
     ],
     "destination": [
      "obj-64",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-64",
      0
     ],
     "destination": [
      "obj-5",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-66",
      0
     ],
     "destination": [
      "obj-67",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      11
     ],
     "destination": [
      "obj-59",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      10
     ],
     "destination": [
      "obj-62",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      9
     ],
     "destination": [
      "obj-37",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      8
     ],
     "destination": [
      "obj-38",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      7
     ],
     "destination": [
      "obj-41",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      6
     ],
     "destination": [
      "obj-42",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      5
     ],
     "destination": [
      "obj-45",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      4
     ],
     "destination": [
      "obj-46",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      3
     ],
     "destination": [
      "obj-49",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      2
     ],
     "destination": [
      "obj-50",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      1
     ],
     "destination": [
      "obj-54",
      0
     ]
    }
   },
   {
    "patchline": {
     "source": [
      "obj-67",
      0
     ],
     "destination": [
      "obj-27",
      0
     ]
    }
   }
  ],
  "parameters": {
   "obj-37": [
    "Low Sens",
    "Low Sens",
    0
   ],
   "obj-38": [
    "Low Gate",
    "Low Gate",
    0
   ],
   "obj-41": [
    "Mid Sens",
    "Mid Sens",
    0
   ],
   "obj-42": [
    "Mid Gate",
    "Mid Gate",
    0
   ],
   "obj-45": [
    "High Sens",
    "High Sens",
    0
   ],
   "obj-46": [
    "High Gate",
    "High Gate",
    0
   ],
   "obj-49": [
    "Hold",
    "Hold",
    0
   ],
   "obj-50": [
    "Smooth",
    "Smooth",
    0
   ],
   "obj-54": [
    "Send Env",
    "Send Env",
    0
   ],
   "obj-56": [
    "Test",
    "Test",
    0
   ],
   "obj-59": [
    "Channel",
    "Channel",
    0
   ],
   "obj-62": [
    "Port",
    "Port",
    0
   ]
  },
  "dependency_cache": [],
  "latency": 0,
  "is_mpe": 0
 }
}