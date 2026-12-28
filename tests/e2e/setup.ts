// Opens registration while the tests run, because only invited people may register otherwise.
import { execFileSync } from 'node:child_process';

import { root } from './accounts.ts';

const settings = (...change: string[]) =>
    execFileSync('docker', ['compose', 'exec', '-T', 'app', 'geotrove', ...change], { cwd: root });

export default function setup() {
    settings('settings:set', 'open_registration', 'true');
    return () => settings('settings:reset', 'open_registration');
}
