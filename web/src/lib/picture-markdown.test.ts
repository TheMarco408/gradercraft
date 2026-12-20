import { describe, expect, it } from 'vitest';
import { pictureInsertion } from './picture-markdown';

describe('pictureInsertion', () => {
  it('adds an Image section under a question', () => {
    expect(
      pictureInsertion(
        '- (4 points) Use the graph.',
        'assets/a.png',
        'graph.png'
      )
    ).toEqual({
      picture: '\n  - **Image**\n    - ![graph](assets/a.png){width=60%}',
      atLineEnd: true,
    });
  });

  it('indents under a part', () => {
    expect(
      pictureInsertion(
        '  - (2 points) Part',
        'assets/a.png',
        'Screenshot 1.png'
      ).picture
    ).toBe('\n    - **Image**\n      - ![](assets/a.png){width=60%}');
  });

  it('is just the picture elsewhere', () => {
    expect(pictureInsertion('    - ', 'assets/a.png', 'x.png').atLineEnd).toBe(
      true
    );
    expect(pictureInsertion('  - **Image**', 'assets/a.png', 'x.png')).toEqual({
      picture: '![x](assets/a.png){width=60%}',
      atLineEnd: false,
    });
    expect(pictureInsertion('', 'assets/a.png', 'x.png').atLineEnd).toBe(false);
  });
});
