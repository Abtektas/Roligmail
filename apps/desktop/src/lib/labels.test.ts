import { labelTree } from './labels';

test('labels_go_under_a_label_that_exists', () => {
  const rows = labelTree(['work b', 'Work/A/x', 'Work', 'Club/Boats', 'work/a', 'Work/A']);
  expect(rows.map((r) => [r.depth, r.short, r.name])).toEqual([
    // There is no label "Club" to put it under.
    [0, 'Club/Boats', 'Club/Boats'],
    [0, 'Work', 'Work'],
    [0, 'work/a', 'work/a'],
    [1, 'A', 'Work/A'],
    [2, 'x', 'Work/A/x'],
    [0, 'work b', 'work b'],
  ]);
});
