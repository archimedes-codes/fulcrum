/**
 * Material 3 Expressive motion physics tokens for `motion/react`.
 *
 * SOURCE: M3 Expressive motion tokens (`ExpressiveMotionTokens.kt` /
 * `StandardMotionTokens.kt` v0_14_0):
 *   Expressive spatial: fast (zeta=0.6, k=800), default (zeta=0.8, k=380),
 *                       slow (zeta=0.8, k=200)
 *   Expressive effects: fast (zeta=1.0, k=3800), default (zeta=1.0, k=1600),
 *                       slow (zeta=1.0, k=800)
 *   Standard spatial:   fast (zeta=0.9, k=1400) — used for split-button menu
 *                       chevron rotation per M3 split-button motion spec.
 *
 * CONVERSION: Compose expresses damping as a dimensionless damping ratio
 * (`zeta`), whereas `motion/react`'s spring physics takes the absolute damping
 * coefficient `c = 2 * zeta * sqrt(stiffness * mass)` (with `mass = 1`).
 * Effects springs are critically damped (`zeta = 1.0`, zero overshoot) in both
 * schemes because opacity and color must never bounce.
 */
export const M3_SPRING = {
  /** Small components: buttons, icon buttons, switches, active indicators. */
  fastSpatial: {
    type: "spring" as const,
    stiffness: 800,
    damping: 33.94,
    mass: 1,
  },
  /** Partial-screen transitions: side sheets, floating composer, expanded panels. */
  defaultSpatial: {
    type: "spring" as const,
    stiffness: 380,
    damping: 31.19,
    mass: 1,
  },
  /** Large / full-screen transitions. */
  slowSpatial: {
    type: "spring" as const,
    stiffness: 200,
    damping: 22.63,
    mass: 1,
  },
  /** Split-button chevron rotation (M3 specifies standard, not expressive). */
  standardFastSpatial: {
    type: "spring" as const,
    stiffness: 1400,
    damping: 67.35,
    mass: 1,
  },
  /** Color / opacity changes on small controls (critically damped, no overshoot). */
  fastEffects: {
    type: "spring" as const,
    stiffness: 3800,
    damping: 123.29,
    mass: 1,
  },
  /** Color / opacity changes on panels and reveals (critically damped, no overshoot). */
  defaultEffects: {
    type: "spring" as const,
    stiffness: 1600,
    damping: 80,
    mass: 1,
  },
  /** Slow color / opacity transitions (critically damped, no overshoot). */
  slowEffects: {
    type: "spring" as const,
    stiffness: 800,
    damping: 56.57,
    mass: 1,
  },
} as const;

/** Reduced-motion fallback (our design decision, not in M3): instant settle. */
export const M3_REDUCED_TRANSITION = {
  duration: 0.01,
} as const;
