<script lang="ts">
  let { class: className = "size-6" }: { class?: string } = $props();
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  viewBox="0 0 256 256"
  class={className}
  aria-hidden="true"
>
  <defs>
    <linearGradient id="hlab-tile" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#23262b" />
      <stop offset="1" stop-color="#141518" />
    </linearGradient>
    <linearGradient id="hlab-glass" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#b9eadb" />
      <stop offset="1" stop-color="#5fbfa6" />
    </linearGradient>
    <linearGradient id="hlab-liquid" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#97d7c5" stop-opacity="0.30" />
      <stop offset="1" stop-color="#97d7c5" stop-opacity="0.12" />
    </linearGradient>
    <clipPath id="hlab-flask-inside">
      <path d="M108 52 V104 L62 186 Q54 204 74 206 H182 Q202 204 194 186 L148 104 V52 Z" />
    </clipPath>
  </defs>
  <rect x="8" y="8" width="240" height="240" rx="56" fill="url(#hlab-tile)" />
  <rect x="8.5" y="8.5" width="239" height="239" rx="55.5" fill="none" stroke="#ffffff" stroke-opacity="0.08" />
  <rect x="40" y="132" width="176" height="90" fill="url(#hlab-liquid)" clip-path="url(#hlab-flask-inside)" />
  <g stroke="#97d7c5" stroke-width="5" stroke-linecap="round" fill="none" clip-path="url(#hlab-flask-inside)">
    <path d="M100 172 C114 172 116 152 128 152" />
    <path d="M100 172 C114 172 116 190 128 190" />
    <path d="M128 152 C142 152 144 172 158 172" />
    <path d="M128 190 C142 190 144 172 158 172" />
  </g>
  <g fill="#e9f8f3">
    <circle cx="96" cy="172" r="10" />
    <circle cx="128" cy="152" r="9" />
    <circle cx="128" cy="190" r="9" />
  </g>
  <circle cx="162" cy="172" r="11" fill="#97d7c5" />
  <path
    d="M108 52 V104 L62 186 Q54 204 74 206 H182 Q202 204 194 186 L148 104 V52"
    fill="none"
    stroke="url(#hlab-glass)"
    stroke-width="10"
    stroke-linejoin="round"
    stroke-linecap="round"
  />
  <path d="M96 50 H160" fill="none" stroke="url(#hlab-glass)" stroke-width="10" stroke-linecap="round" />
  <circle cx="176" cy="74" r="6" fill="#97d7c5" opacity="0.9" />
  <circle cx="190" cy="52" r="4" fill="#97d7c5" opacity="0.6" />
</svg>
