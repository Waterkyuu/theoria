import { Header } from "../../components/ui/controls";
import { tr } from "../../utils/i18n";

/**
 * Keep the reserved route separate from the floating environment inspector.
 */
const Agents = () => {
	return <Header title={tr("Agent access", "Agent 接入")} />;
};

export { Agents };
