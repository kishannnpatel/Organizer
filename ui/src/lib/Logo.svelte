<script lang="ts">
  /* Logo d'Organizer : un « O » en six pales qui tournent (un diaphragme qui met de l'ordre,
     ou le ventilateur du Mac) et, au centre, le fichier enfin à sa place.
     Même dessin que l'icône de l'application (design/logo.svg) ; couleurs : tokens.css. */
  let { size = 40 }: { size?: number } = $props();
</script>

<svg class="logo" width={size} height={size} viewBox="100 100 824 824" aria-hidden="true" focusable="false">
  <rect x="100" y="100" width="824" height="824" rx="186" fill="var(--logo-tile)" />
  <path d="M 523.1 194.2 A 318 318 0 0 1 781.7 343.5 L 679.1 494.4 A 168 168 0 0 0 590.9 363.7 Z" fill="var(--logo-blade-1)" />
  <path d="M 792.8 362.7 A 318 318 0 0 1 792.8 661.3 L 610.7 647.9 A 168 168 0 0 0 679.9 506.1 Z" fill="var(--logo-blade-2)" />
  <path d="M 781.7 680.5 A 318 318 0 0 1 523.1 829.8 L 443.7 665.5 A 168 168 0 0 0 601.0 654.5 Z" fill="var(--logo-blade-3)" />
  <path d="M 500.9 829.8 A 318 318 0 0 1 242.3 680.5 L 344.9 529.6 A 168 168 0 0 0 433.1 660.3 Z" fill="var(--logo-blade-4)" />
  <path d="M 231.2 661.3 A 318 318 0 0 1 231.2 362.7 L 413.3 376.1 A 168 168 0 0 0 344.1 517.9 Z" fill="var(--logo-blade-5)" />
  <path d="M 242.3 343.5 A 318 318 0 0 1 500.9 194.2 L 580.3 358.5 A 168 168 0 0 0 423.0 369.5 Z" fill="var(--logo-blade-6)" />
  <path d="M 475 453 H 537 L 571 487 V 549 Q 571 571 549 571 H 475 Q 453 571 453 549 V 475 Q 453 453 475 453 Z" fill="var(--logo-file)" />
  <path d="M 537 453 V 479 Q 537 487 545 487 H 571 Z" fill="var(--logo-fold)" />
</svg>

<style>
  .logo {
    display: block;
    flex: none;
  }
</style>
