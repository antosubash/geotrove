// Makes an archive of photos that say where they were taken, out of a sample photo.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

/** Longitude and latitude. */
export type Place = [number, number];

type Entry = [tag: number, type: 2 | 3 | 4 | 5, values: string | number[]];

/**
 * A photo per entry, named `photo-001.jpg` and so on, made from the samples in turn. `null` makes one that does not
 * say where it is.
 */
export function archiveOf(sample: string | string[], places: (Place | null)[]): { path: string; remove: () => void } {
    const folder = mkdtempSync(join(tmpdir(), 'geotrove-photos-'));
    const samples = [sample].flat().map((path) => readFileSync(path));
    const names = places.map((place, index) => {
        const jpeg = samples[index % samples.length]!;
        const name = `photo-${String(index + 1).padStart(3, '0')}.jpg`;
        // The camera's own data goes right behind the first two bytes, which start every JPEG file.
        const photo = Buffer.concat([jpeg.subarray(0, 2), cameraData(place, index), jpeg.subarray(2)]);
        writeFileSync(join(folder, name), photo);

        return name;
    });
    execFileSync('zip', ['-q', '-0', 'photos.zip', ...names], { cwd: folder });

    return { path: join(folder, 'photos.zip'), remove: () => rmSync(folder, { recursive: true }) };
}

/** An EXIF segment with a time that differs for each photo, and with the place. */
function cameraData(place: Place | null, index: number): Buffer {
    const clock = `2024:05:31 ${two(8 + Math.floor(index / 60))}:${two(index % 60)}:00`;
    const start = 8;
    const camera = directory([[0x9003, 2, clock]], start + 2 + 2 * 12 + 4);
    const gps = place
        ? directory(
              [
                  [1, 2, place[1] < 0 ? 'S' : 'N'],
                  [2, 5, degrees(place[1])],
                  [3, 2, place[0] < 0 ? 'W' : 'E'],
                  [4, 5, degrees(place[0])],
                  [16, 2, 'T'],
                  [17, 5, [(index * 10) % 360, 1]],
              ],
              start + 2 + 2 * 12 + 4 + camera.length,
          )
        : directory([], 0);
    const main = directory(
        [
            [0x8769, 4, [start + 30]],
            [0x8825, 4, [start + 30 + camera.length]],
        ],
        start,
    );
    const body = Buffer.concat([Buffer.from('Exif\0\0MM\0*\0\0\0\x08', 'latin1'), main, camera, gps]);
    const head = Buffer.from([0xff, 0xe1, 0, 0]);
    head.writeUInt16BE(body.length + 2, 2);

    return Buffer.concat([head, body]);
}

/** One list of tags, whose longer values follow it. `offset` is where it will stand. */
function directory(entries: Entry[], offset: number): Buffer {
    const list = Buffer.alloc(2 + entries.length * 12 + 4);
    list.writeUInt16BE(entries.length, 0);
    const longer: Buffer[] = [];
    let next = offset + list.length;
    entries.forEach(([tag, type, values], index) => {
        const at = 2 + index * 12;
        const bytes = typeof values === 'string' ? Buffer.from(`${values}\0`, 'latin1') : numbers(values);
        list.writeUInt16BE(tag, at);
        list.writeUInt16BE(type, at + 2);
        list.writeUInt32BE(typeof values === 'string' ? bytes.length : values.length / (type === 5 ? 2 : 1), at + 4);
        if (bytes.length <= 4) {
            bytes.copy(list, at + 8);
        } else {
            list.writeUInt32BE(next, at + 8);
            longer.push(bytes);
            next += bytes.length;
        }
    });

    return Buffer.concat([list, ...longer]);
}

function numbers(values: number[]): Buffer {
    const bytes = Buffer.alloc(values.length * 4);
    values.forEach((value, index) => bytes.writeUInt32BE(value, index * 4));

    return bytes;
}

/** Degrees, minutes and seconds, each as a fraction. */
function degrees(value: number): number[] {
    const seconds = Math.round(Math.abs(value) * 3_600_000);

    return [Math.floor(seconds / 3_600_000), 1, Math.floor(seconds / 60_000) % 60, 1, seconds % 60_000, 1000];
}

function two(value: number): string {
    return String(value).padStart(2, '0');
}
