export interface Pet {
  id: number;
  name: string;
  species: string;
}

export type NewPet = Pick<Pet, 'name' | 'species'>;
export type PetPatch = Partial<NewPet>;

const SPECIES_LABELS: Record<string, string> = {
  cat: 'Gato',
  dog: 'Perro',
  bird: 'Ave',
  rabbit: 'Conejo',
  other: 'Otro',
};

const SPECIES_EMOJI: Record<string, string> = {
  cat: '🐈',
  dog: '🐕',
  bird: '🦜',
  rabbit: '🐇',
  other: '🐾',
};

export function speciesLabel(species: string): string {
  return SPECIES_LABELS[species.toLocaleLowerCase()] ?? capitalize(species);
}

export function speciesEmoji(species: string): string {
  return SPECIES_EMOJI[species.toLocaleLowerCase()] ?? '🐾';
}

export function speciesTone(species: string): string {
  const normalized = species.toLocaleLowerCase();
  if (normalized === 'cat') return 'cat';
  if (normalized === 'dog') return 'dog';
  if (normalized === 'bird') return 'bird';
  if (normalized === 'rabbit') return 'rabbit';
  return 'other';
}

function capitalize(value: string): string {
  const trimmed = value.trim();
  return trimmed ? trimmed[0].toLocaleUpperCase() + trimmed.slice(1) : 'Mascota';
}
