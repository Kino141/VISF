# Profiling GTA VI (PengVIn) on the Steam Deck

A step-by-step guide for the Claude running on the Deck: measure first, then find out what limits
the frame rate, then fix the biggest cost. Save every result under `~/deck-prof/` and keep it so you
can compare before and after each change and take it back to the Windows PC.

## 0. Realistic target

| | Steam Deck | Series X (what 1.0.2.1 was built for) |
|---|---|---|
| GPU | ~1.6 TFLOPS RDNA 2 | ~12 TFLOPS RDNA 2 |
| CPU | 4 Zen 2 cores, 2.4–3.5 GHz | 8 Zen 2 cores, 3.8 GHz |
| Memory | 16 GB LPDDR5 shared, ~88 GB/s | 16 GB GDDR6, up to 560 GB/s |

The console version runs at 30 fps, so a **stable 30 fps at a low render resolution with
upscaling** is the goal. Most of the gain comes from rendering less, not from making the same work
faster.

## 1. Setup (Desktop Mode)

```sh
mkdir -p ~/deck-prof/{mangohud,perf,rgp,notes}
# A container for tools: SteamOS's system files are read-only, and this changes nothing on them.
distrobox create -n prof -i archlinux:latest
distrobox enter prof -- sudo pacman -Syu --noconfirm perf git base-devel
```

- Clone the PengVIn source into `~/src/PengVIn` and run Claude from there, so it can read the
  source and the results together.
- **Fixed test conditions** (write them in `~/deck-prof/notes/conditions.md`):
  - In the performance overlay, set a fixed TDP (15 W) and GPU clock (1600 MHz), the frame limit off,
    and the refresh rate at 60 Hz.
  - Use the same save and the same route every run: **(a)** stand still for 20 s in the densest city
    spot, **(b)** drive the same 60 s loop, **(c)** do a fast camera spin.
  - Run each test twice: the first run on a cold shader cache, the second on a warm one.

## 2. Baseline: frame times and CPU vs GPU load (MangoHud)

MangoHud comes with SteamOS.

```sh
MANGOHUD=1 \
MANGOHUD_CONFIG="fps,frametime,cpu_load,core_load,gpu_load,gpu_core_clock,gpu_mem_clock,vram,ram,log_duration=60,autostart_log=5,output_folder=$HOME/deck-prof/mangohud" \
  <pengvin launch command>
```

- Logging starts 5 s after launch. Press **Shift_L+F2** to log again for each test route.
- What to read from the CSVs: average fps, 1% low, the frame-time 99th percentile, and the average
  GPU load and per-core CPU load.

| Pattern | What limits the frame rate | Go to |
|---|---|---|
| GPU load at 95–100% | The GPU | §4 |
| GPU load below 85%, one or two cores near 100% | The CPU (the game's threads or PengVIn) | §3 |
| Average is fine, frame-time spikes that are much smaller on the warm run | Shader compiles | §5 |
| Spikes while driving that the warm run doesn't fix | Streaming / disk reads | §6 |

Record the baseline in `~/deck-prof/notes/baseline.md`.

## 3. When the CPU is the limit: where the time goes (perf)

```sh
distrobox enter prof
PID=$(pgrep -f game_scarlett_master | head -1)
perf record -g -F 499 -p "$PID" -o ~/deck-prof/perf/city.data -- sleep 30
perf report -i ~/deck-prof/perf/city.data --no-children --sort dso,symbol --stdio > ~/deck-prof/perf/city.txt
```

The `dso` column shows which part the time is spent in:
- **The game's own code:** cut what the game does (fewer peds and traffic, update distant entities
  less often). This means hooking game settings, VISF-style.
- **PengVIn:** the OS-call translation, locks or the graphics layer. Fix it in the PengVIn source.
- **RADV / `libvulkan_radeon.so`:** too many draws or too much state churn. Batch barriers and
  descriptor updates in PengVIn's D3D12→Vulkan layer.
- **The kernel:** syscalls or page faults (memory mapping, file reads, futexes).

Also check thread placement. With only 4 cores, too many busy threads slow each other down:
```sh
ps -L -o tid,psr,pcpu,comm -p "$PID" | sort -k3 -nr | head -20 > ~/deck-prof/perf/threads.txt
```

## 4. When the GPU is the limit: which render passes cost the most

- Watch live GPU use with **`amdgpu_top`** (in the container; it's in the AUR or as a release binary).
- For a per-frame breakdown, use a **Radeon GPU Profiler capture**:
  ```sh
  MESA_VK_TRACE=rgp MESA_VK_TRACE_PER_SUBMIT=0 <pengvin launch command>
  ```
  Press the capture trigger (PengVIn / RADV docs) in the dense city spot. Captures go to `/tmp`;
  copy them to `~/deck-prof/rgp/`. Open them in RGP on a PC.
- List the five most expensive passes (shadows, lighting, volumetrics, reflections, post-processing)
  with their ms per frame in `~/deck-prof/notes/gpu-passes.md`.

What to change, in order of gain:
1. **Render resolution** down to 360p–540p, with FSR upscaling (a PengVIn option or Gamescope FSR).
2. **Shadows:** resolution and the number of cascades.
3. **Volumetrics, reflections, ray tracing** (if the Xbox build uses ray tracing): turn off or lower.
4. **LOD / draw distance, foliage density.**

## 5. Shader stutter

```sh
MESA_SHADER_CACHE_DIR=$HOME/.cache/mesa_shader_cache \
MESA_SHADER_CACHE_MAX_SIZE=4G \
  <pengvin launch command>
```

- Compare the cold and warm MangoHud runs. Spikes that go away on the warm run are pipeline compiles.
- Find in the PengVIn source where it creates Vulkan pipelines. Add a timing log there and a
  persistent `VkPipelineCache` written to disk if it doesn't already have one, then look at
  background or ahead-of-time compiling.

## 6. Streaming / disk

```sh
distrobox enter prof -- sudo pacman -S --noconfirm sysstat
iostat -x 1 60 > ~/deck-prof/notes/iostat-drive.txt   # during the driving route
```

- If disk use reaches 100% during the spikes, read ahead and load assets asynchronously in PengVIn's
  file layer, or move the game to the internal SSD.

## 7. After each change

1. Run the same routes, with MangoHud logging to `~/deck-prof/mangohud/<change-name>/`.
2. Add a row to `~/deck-prof/notes/results.md`:

   | Change | Avg fps | 1% low | p99 frame time | GPU % | Busiest core % |
   |---|---|---|---|---|---|

3. Keep only the changes that improve the 1% low or the p99 frame time, not just the average.

## Taking the results back

```sh
tar czf ~/deck-prof-$(date +%F).tgz -C ~ deck-prof
```

Copy the archive to the Windows PC. The notes in `notes/` are enough for Claude to continue from
there.
