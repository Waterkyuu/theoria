import { computed, effect, keymap, resource, signal } from "nsh";
import { Work } from "theoria-native";
import { report } from "../utils/error";
import { AGENTS } from "../constants/agents";
import type { Kind, Probe } from "../types/work";

const AGENT_KINDS = Object.keys(AGENTS) as Kind[];

/**
 * Enumerate processes only while a picker is visible. Keep configuration probes
 * alive across menu changes so a quick selection can still capture its model.
 */
const useAgentMenu = () => {
	const menu = signal<
		"agents" | "environment" | "skills" | "permissions" | null
	>(null);
	const selected = signal<Kind[]>([]);
	const visible = computed(
		() => menu() === "agents" || menu() === "environment",
	);
	const processes = resource(
		visible,
		async () => (await Work.processes()) as Record<Kind, boolean>,
	);
	const running = computed(() =>
		AGENT_KINDS.filter((kind) => processes()?.[kind]),
	);
	const rows = computed(() => (menu() === "agents" ? running() : AGENT_KINDS));
	const probed = computed<boolean>((previous) => previous || visible());
	effect(() => {
		if (menu())
			return keymap.bind("escape", () => menu.set(null), { when: "always" });
	});
	effect(() => {
		if (processes.error()) report(processes.error());
	});
	const probes = AGENT_KINDS.map((kind) =>
		resource(probed, async () => (await Work.inspect(kind)) as Probe),
	);
	const probe = (kind: Kind) => probes[AGENT_KINDS.indexOf(kind)];
	return { menu, selected, processes, running, rows, probe };
};

export { useAgentMenu };
