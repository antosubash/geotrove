import type { ContentTile } from '@/lib/map-draft';

/**
 * The ids of the tiles that share a row also on a phone: two numbers of half the width that follow each other. A number
 * without such a neighbour gets the whole row, so that nothing stays empty beside it.
 */
export function besideOnPhone(tiles: Pick<ContentTile, 'id' | 'type' | 'width'>[]): Set<string> {
    const beside = new Set<string>();
    const isSmall = (tile?: Pick<ContentTile, 'type' | 'width'>) => tile?.type === 'number' && tile.width === 'half';
    for (let index = 0; index < tiles.length - 1; index++) {
        const [one, next] = [tiles[index]!, tiles[index + 1]!];
        if (!isSmall(one) || !isSmall(next)) continue;
        beside.add(one.id).add(next.id);
        index++;
    }

    return beside;
}
