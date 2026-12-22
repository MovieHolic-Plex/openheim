// Jointed model: rigid parts in a parent hierarchy, posed by code every frame.
import { mat } from './math.js';

export class Rig {
  /** @param parts {name: {mesh?, at:[x,y,z], parent?}} - list parents before children. */
  constructor(parts) { this.parts = parts; }

  /** @param pose {name: {rot?, move?, size?, hidden?}}. Returns the world matrix of each part. */
  draw(renderer, root, pose = {}, tint) {
    const world = {};
    for (const [name, part] of Object.entries(this.parts)) {
      const p = pose[name] || {}, m = p.move || [0, 0, 0];
      const local = mat.trs([part.at[0] + m[0], part.at[1] + m[1], part.at[2] + m[2]], p.rot, p.size ?? 1);
      world[name] = mat.mul(part.parent ? world[part.parent] : root, local);
      if (part.mesh && !p.hidden) renderer.draw(part.mesh, world[name], tint);
    }
    return world;
  }
}
