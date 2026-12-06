<script lang="ts">
  // A grass block seen in 3D (isometric, three faces), drawn here: 8×8
  // pixel textures mapped onto the top, left and right faces, with the side
  // faces shaded. Our own drawing, not Mojang's artwork.
  let { size = 32 }: { size?: number } = $props();

  type Px = [number, number, string];

  const G = "#6aab3c"; // grass
  const GL = "#83c650";
  const GD = "#538f2c";
  const D = "#8b5a36"; // dirt
  const DD = "#6b4226";
  const DL = "#a3714a";

  // Top: grass with lighter and darker blades.
  const top: Px[] = [];
  const topLight = ["1,0", "5,1", "2,3", "7,3", "0,5", "4,5", "6,6", "3,7"];
  const topDark = ["3,1", "7,0", "0,2", "5,4", "2,6", "7,7", "1,7", "6,2"];
  for (let y = 0; y < 8; y++)
    for (let x = 0; x < 8; x++) {
      const k = `${x},${y}`;
      top.push([x, y, topLight.includes(k) ? GL : topDark.includes(k) ? GD : G]);
    }

  // Sides: two rows of grass with a ragged edge over dirt.
  const drip = [3, 2, 3, 2, 2, 3, 2, 3];
  const dirtDark = ["1,4", "5,3", "3,6", "6,5", "0,7", "7,6", "4,4"];
  const dirtLight = ["2,5", "6,7", "0,4", "4,7", "7,3"];
  const side: Px[] = [];
  for (let y = 0; y < 8; y++)
    for (let x = 0; x < 8; x++) {
      const k = `${x},${y}`;
      const grass = y < drip[x];
      side.push([
        x,
        y,
        grass ? (y === 0 && x % 3 === 0 ? GL : G) : dirtDark.includes(k) ? DD : dirtLight.includes(k) ? DL : D,
      ]);
    }

  // The cube in a 32×32 box: top corner (16,2), side corners (3,8.5) and
  // (29,8.5), front corner (16,15); faces 15 units tall.
  const faces = [
    { px: top, m: "matrix(1.625 0.8125 -1.625 0.8125 16 2)", shade: 0 },
    { px: side, m: "matrix(1.625 0.8125 0 1.875 3 8.5)", shade: 0.18 },
    { px: side, m: "matrix(1.625 -0.8125 0 1.875 16 15)", shade: 0.36 },
  ];
</script>

<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
  {#each faces as f, i (i)}
    <g transform={f.m}>
      {#each f.px as [x, y, c] (`${x},${y}`)}
        <!-- A hair larger than a pixel so no seams show between them. -->
        <rect {x} {y} width="1.04" height="1.04" fill={c} />
      {/each}
      {#if f.shade}<rect width="8" height="8" fill="#000" opacity={f.shade} />{/if}
    </g>
  {/each}
</svg>
