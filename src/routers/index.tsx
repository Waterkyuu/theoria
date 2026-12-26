import { BenchmarkDetail } from "../pages/benchmark-runs/index";
import { BenchmarkLibrary } from "../pages/benchmark/index";
import { page } from "../stores/desktop";
import { Settings } from "../pages/settings/index";
import { Board } from "../pages/board/index";
import { SkillLibrary } from "../pages/skills/index";
import { Agents } from "../pages/agents/index";
import { Compose } from "../pages/work/index";
import { WorkDetail } from "../pages/work-results/index";

const Screen = () => {
	const current = page();
	switch (current.name) {
		case "compose":
			return <Compose />;
		case "agents":
			return <Agents />;
		case "work":
			return <WorkDetail id={current.id} />;
		case "board":
			return <Board />;
		case "skills":
			return <SkillLibrary />;
		case "benchmarks":
			return <BenchmarkLibrary mount={current.mount} />;
		case "benchmark":
			return <BenchmarkDetail id={current.id} />;
		case "settings":
			return <Settings />;
	}
};

export { Screen };
