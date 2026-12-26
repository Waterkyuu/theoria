import { Shell, Skills, Work } from "theoria-native";
import type { Skill } from "~/types/work";

/**
 * Share the personal library across visits until a skill or mount changes.
 */
const skillLibrary = () => ({
	queryKey: ["skills", "library"],
	queryFn: () => Skills.list(),
});

/**
 * The sidebar needs only the names of mounted skills.
 *
 * @example
 * mountedSkills("workspace-id")
 */
const mountedSkills = (id: string) => ({
	queryKey: ["skills", "mounted", id],
	queryFn: () => Shell.skills(id),
});

/**
 * Scope eligible skill identifiers to the selected task workspace.
 *
 * @example
 * taskSkills(null)
 */
const taskSkills = (id: string | null) => ({
	queryKey: ["skills", "eligible", id],
	queryFn: async () => (await Work.skills(id)) as Skill[],
});

export { skillLibrary, mountedSkills, taskSkills };
