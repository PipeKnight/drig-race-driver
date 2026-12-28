#!/usr/bin/env python3
"""Self-test of tools/dev_dashboard: history, time windows and made-up machines with AMD, Intel, ARM and no graphics.

Run: python3 -I -m unittest discover -s tools/tests -p test_dev_dashboard.py
"""
import importlib.util, json, os, pathlib, tempfile, time, unittest

SOURCE = pathlib.Path(__file__).resolve().parents[1] / 'dev_dashboard' / 'dev_dashboard.py'


class Case(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location('dev_dashboard', SOURCE); self.d = importlib.util.module_from_spec(spec); spec.loader.exec_module(self.d)
        folder = tempfile.TemporaryDirectory(); self.addCleanup(folder.cleanup); self.root = pathlib.Path(folder.name)
        self.d.C.update(state_dir=str(self.root / 'state'), sysroot=str(self.root / 'sys-root'))

    def put(self, files):
        for name, text in files.items():
            p = self.root / 'sys-root' / name.lstrip('/'); p.parent.mkdir(parents=True, exist_ok=True); p.write_text(str(text) + '\n')

    # ---- machines ----

    def test_amd_machine(self):
        self.put({'/proc/stat': 'cpu 10 0 10 80 0 0 0 0\ncpu0 5 0 5 40 0 0 0 0\ncpu1 5 0 5 40 0 0 0 0\nintr 1', '/sys/class/hwmon/hwmon0/name': 'k10temp',
                  '/sys/class/hwmon/hwmon0/temp1_input': 71000, '/sys/class/hwmon/hwmon0/temp1_label': 'Tctl', '/sys/class/hwmon/hwmon0/temp3_input': 61500, '/sys/class/hwmon/hwmon0/temp3_label': 'Tdie',
                  '/sys/class/drm/card1/device/vendor': '0x1002', '/sys/class/drm/card1-DP-1/status': 'connected', '/sys/class/drm/card1/device/gpu_busy_percent': 37,
                  '/sys/class/drm/card1/device/mem_info_vram_used': 2 ** 31, '/sys/class/drm/card1/device/mem_info_vram_total': 2 ** 34,
                  '/sys/class/drm/card1/device/hwmon/hwmon3/power1_average': 85000000, '/sys/class/drm/card1/device/hwmon/hwmon3/temp1_input': 55000})
        self.assertEqual(self.d.core_groups(), ({0, 1}, set())); self.assertEqual(self.d.cpu_temp(), [61.5, None]); self.assertEqual(self.d.gpu_kind(), 'amd')
        self.d.amd_sample(); g = self.d.gpu_now(); self.assertEqual((g['count'], g['util'], g['power'], g['temp'], g['mem'], g['total']), (1, 37, 85, 55, 2, 16))

    def test_intel_hybrid_with_intel_graphics(self):
        rc6 = '/sys/class/drm/card0/gt/gt0/rc6_residency_ms'
        self.put({'/sys/devices/cpu_core/cpus': '0-3', '/sys/devices/cpu_atom/cpus': '4-5,7', '/sys/class/drm/card0/device/vendor': '0x8086', rc6: 1000,
                  '/sys/class/hwmon/hwmon2/name': 'coretemp', '/sys/class/hwmon/hwmon2/temp1_label': 'Package id 0', '/sys/class/hwmon/hwmon2/temp1_input': 80000, '/sys/class/hwmon/hwmon2/temp1_crit': 100000,
                  '/sys/class/hwmon/hwmon2/temp2_label': 'Core 0', '/sys/class/hwmon/hwmon2/temp2_input': 82000})
        self.assertEqual(self.d.core_groups(), ({0, 1, 2, 3}, {4, 5, 7})); self.assertEqual(self.d.cpu_temp(), [80, 100]); self.assertEqual(self.d.gpu_kind(), 'intel')
        t = time.time(); self.d.intel_sample(t - 10); self.assertIsNone(self.d.gpu_now())
        self.put({rc6: 8500}); self.d.intel_sample(t); self.assertAlmostEqual(self.d.gpu_now()['util'], 25, places=3)     # slept 7.5 of 10 s

    def test_arm_without_graphics(self):
        self.put({f'/sys/devices/system/cpu/cpu{i}/cpu_capacity': 446 if i < 2 else 1024 for i in range(4)}); self.put({'/sys/class/thermal/thermal_zone0/type': 'cpu-thermal', '/sys/class/thermal/thermal_zone0/temp': 48000})
        self.assertEqual(self.d.core_groups(), ({2, 3}, {0, 1})); self.assertEqual(self.d.cpu_temp(), [48, None]); self.assertEqual(self.d.gpu_kind(), 'none'); self.assertIsNone(self.d.gpu_now())

    def test_several_nvidia_cards(self):
        for l in ('0, 90, 60.5, 70, 1024, 2048', '1, 10, [N/A], 40, 0, 2048'): self.d.nvidia_line(l)
        g = self.d.gpu_now(); self.assertEqual((g['count'], g['util'], g['power'], g['temp'], g['mem'], g['total']), (2, 50, 60.5, 70, 1, 4))

    # ---- history ----

    def write_raw(self, now, days, step=10):
        os.makedirs(self.root / 'state'); start = int(now - days * 86400)
        with open(self.root / 'state' / 'history', 'w') as f: f.writelines(f'{t} 50.0 40.0 None 50.0 40.0 None {10 + (t - start) // 86400}\n' for t in range(start, int(now), step))
        return start

    def test_long_history_survives_the_trim(self):
        now = 1798000000; start = self.write_raw(now, 10, 60); self.d.load_history(now); self.d.raw.clear(); self.d.raw.extend(p for p in self.d.rows(self.root / 'state' / 'history') if p[0] > now - 96 * 3600)
        self.assertLess(self.d.first_time() - start, 600)
        w = self.d.window(10 * 24, now); self.assertGreaterEqual(len(w), 355); self.assertLessEqual(len(w), 361); self.assertEqual((w[0][7], w[-1][7], w[0][3]), (10, 19, None))
        self.assertTrue(all(b[0] - a[0] < 3000 for a, b in zip(w, w[1:])))
        before = list(self.d.old); self.d.load_history(now); self.assertEqual(before, self.d.old)      # a restart adds nothing twice

    def test_gap_stays_a_gap(self):
        self.d.raw.extend((t, *[1.0] * 7) for t in [*range(0, 3600, 10), *range(7200, 10800, 10)]); w = self.d.window(3, 10800)
        self.assertEqual([round(b[0] - a[0]) for a, b in zip(w, w[1:]) if b[0] - a[0] > 60], [3630])

    def test_running_sampler_stores_a_bucket_once(self):
        self.d.load_history(0)
        for t in range(0, 1810, 10): self.d.raw.append((t, *[float(t < 600)] * 7)); self.d.store_means(list(self.d.raw)[-120:], t)
        self.assertEqual([(m[0], m[1]) for m in self.d.old], [(300, 1), (900, 0), (1500, 0)]); self.assertEqual(len(self.d.rows(self.root / 'state' / 'history-means')), 3)

    # ---- jobs, page ----

    def test_jobs(self):
        j = self.root / 'jobs'; j.mkdir(); now = time.time()
        for name, cmd, rc, age, took in (('web-1', 'npm run build', '0', 100, 90), ('web-2', 'npm run test', '1', 100, 90), ('api-3', 'bash x.sh', '0', 100, 90), ('api-4', 'cargo build', '124', 7200, 5)):
            for ext, text, t in (('sh', cmd, now - age - took), ('pid', '1', now - age), ('rc', rc, now - age)): (j / f'{name}.{ext}').write_text(text); os.utime(j / f'{name}.{ext}', (t, t))
        self.d.C.update(jobs_dir=str(j), topics=[['web', 'Website']]); self.d.jobs(); f = self.d.finished(now - 3600, False, 1)
        self.assertEqual((f['count'], f['hidden'], dict(f['bad']), len(f['rows'])), (2, 1, {'failed': 1}, 1)); self.assertEqual(f['rows'][0]['topic'], 'Website')
        self.assertEqual({x['id']: x['what'] for x in self.d.finished(0, True, 9)['rows']}, {'web-1': 'build', 'web-2': 'tests', 'api-3': 'session script', 'api-4': 'build'})
        self.assertEqual((self.d.minutes('timeout -k 20 45m bash x'), self.d.minutes('timeout 90 bash x'), self.d.minutes('bash x')), (45, 1.5, None))

    def test_more_queues(self):
        j = self.root / 'other'; j.mkdir(); wait, got = '[q] waiting for a gpu slot since 2026-01-02T10:00:00+02:00\n', '[q] gpu slot 1, started 2026-01-02T10:05:00+02:00\n'
        for name, log, rc in (('web-1', wait, None), ('web-2', wait + got + 'output\n', None), ('old-3', wait + got, '0'), ('raw-4', 'no line\n', None), ('gone-5', wait, None)):
            (j / f'{name}.pid').write_text('0' if name == 'gone-5' else '1'); (j / f'{name}.log').write_text(log)
            if rc: (j / f'{name}.rc').write_text(rc)
        self.d.alive = lambda pid: pid == '1'
        q = self.d.more_queue(dict(title='Other', jobs_dir=str(j), topics=[['web-', 'Website']], waiting=r'^\[q\] waiting for a (\w+) slot since (\S+)', running=r'^\[q\] (\w+) slot \d+, started (\S+)'))
        self.assertEqual([[x['job'] for x in q[k]] for k in ('run', 'wait')], [['web-2'], ['web-1']]); self.assertEqual(q['run'][0]['start'] - q['wait'][0]['start'], 300)
        self.assertEqual((q['run'][0]['topic'], q['run'][0]['kind']), ('Website', 'gpu'))

    def test_page_gets_its_settings(self):
        self.d.C.update(title='</script>My server'); p = self.d.page(); self.assertNotIn('/*UI*/null', p); self.assertNotIn('</script>My', p)
        ui = json.loads(p.split('const UI = ', 1)[1].split(';\n', 1)[0]); self.assertEqual((ui['title'], ui['ranges'][-1], ui['jobs'], ui['gpu']), ('</script>My server', 'max', False, 'none'))


if __name__ == '__main__': unittest.main()
