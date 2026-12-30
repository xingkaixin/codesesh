/**
 * Hugeicons 适配层：把图标数据包装成 Solid 组件，保持调用点写 `<Star class="size-4" />`
 * 而不是直接操作底层 SVG 元组。图标选型集中在本文件，换图标只改这里。
 */
import {
  ArrowUpRight01Icon,
  BookOpenTextIcon,
  Bookmark01Icon,
  BrowserIcon,
  CalendarRangeIcon,
  Cancel01Icon,
  CancelCircleIcon,
  CheckIcon,
  CheckListIcon,
  CheckmarkCircle02Icon,
  ChevronDownIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  CircleDashedIcon,
  CircleIcon,
  Clock01Icon,
  ComputerTerminal01Icon,
  CopyIcon,
  DashboardSquare01Icon,
  Delete02Icon,
  Download01Icon,
  EyeIcon,
  EyeOffIcon,
  File01Icon,
  FileAddIcon,
  FileEditIcon,
  FileSearchIcon,
  Folder01Icon,
  FunnelIcon,
  GitBranchIcon,
  Globe02Icon,
  GoalIcon,
  HelpCircleIcon,
  IdeaIcon,
  ImageIcon,
  Invoice01Icon,
  Loading02Icon,
  Message01Icon,
  MessageCancel01Icon,
  MinusSignIcon,
  MoreHorizontalIcon,
  NoteEditIcon,
  PanelLeftCloseIcon,
  PanelLeftOpenIcon,
  PencilIcon,
  Plug01Icon,
  RefreshIcon,
  RobotIcon,
  Search01Icon,
  StarIcon,
  SunIcon,
  UnfoldMoreIcon,
  UserIcon,
  UserMultipleIcon,
  WrenchIcon,
} from "@hugeicons/core-free-icons";
import { omit } from "solid-js";
import type { JSX } from "@solidjs/web";

const SVG_NS = "http://www.w3.org/2000/svg";

export type IconSvgElement = readonly (readonly [
  string,
  Readonly<Record<string, string | number>>,
])[];

export interface IconProps extends Omit<JSX.SvgSVGAttributes<SVGSVGElement>, "children"> {
  size?: number | string;
  strokeWidth?: number | string;
  color?: string;
}

function toKebabAttr(name: string): string {
  return name.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
}

function buildSvgChildren(icon: IconSvgElement): SVGElement[] {
  if (typeof document === "undefined") return [];
  return icon.map(([tag, attrs]) => {
    const el = document.createElementNS(SVG_NS, tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (key === "key") continue;
      // Let outer <svg stroke-width> and Tailwind stroke-* classes cascade to paths.
      if (key === "strokeWidth" && String(value) === "1.5") continue;
      el.setAttribute(toKebabAttr(key), String(value));
    }
    return el;
  });
}

function toIcon(icon: IconSvgElement) {
  return function Icon(props: IconProps): JSX.Element {
    const rest = omit(props, "size", "strokeWidth", "color");
    return (
      <svg
        xmlns={SVG_NS}
        viewBox="0 0 24 24"
        width={props.size ?? 24}
        height={props.size ?? 24}
        fill="none"
        color={props.color}
        stroke="currentColor"
        stroke-width={props.strokeWidth ?? 1.5}
        {...rest}
      >
        {buildSvgChildren(icon)}
      </svg>
    );
  };
}

export const ArrowUpRight = /*#__PURE__*/ toIcon(ArrowUpRight01Icon);
export const BookOpenText = /*#__PURE__*/ toIcon(BookOpenTextIcon);
export const Bookmark = /*#__PURE__*/ toIcon(Bookmark01Icon);
export const Bot = /*#__PURE__*/ toIcon(RobotIcon);
export const CalendarRange = /*#__PURE__*/ toIcon(CalendarRangeIcon);
export const Check = /*#__PURE__*/ toIcon(CheckIcon);
export const CheckCircle2 = /*#__PURE__*/ toIcon(CheckmarkCircle02Icon);
export const ChevronDown = /*#__PURE__*/ toIcon(ChevronDownIcon);
export const ChevronLeft = /*#__PURE__*/ toIcon(ChevronLeftIcon);
export const ChevronRight = /*#__PURE__*/ toIcon(ChevronRightIcon);
export const ChevronUp = /*#__PURE__*/ toIcon(ChevronUpIcon);
export const Circle = /*#__PURE__*/ toIcon(CircleIcon);
export const CircleDashed = /*#__PURE__*/ toIcon(CircleDashedIcon);
export const CircleHelp = /*#__PURE__*/ toIcon(HelpCircleIcon);
export const Clock3 = /*#__PURE__*/ toIcon(Clock01Icon);
export const Copy = /*#__PURE__*/ toIcon(CopyIcon);
export const Download = /*#__PURE__*/ toIcon(Download01Icon);
export const Eye = /*#__PURE__*/ toIcon(EyeIcon);
export const EyeOff = /*#__PURE__*/ toIcon(EyeOffIcon);
export const LayoutDashboard = /*#__PURE__*/ toIcon(DashboardSquare01Icon);
export const FilePenLine = /*#__PURE__*/ toIcon(FileEditIcon);
export const FilePlus2 = /*#__PURE__*/ toIcon(FileAddIcon);
export const FileSearch = /*#__PURE__*/ toIcon(FileSearchIcon);
export const FileText = /*#__PURE__*/ toIcon(File01Icon);
export const Folder = /*#__PURE__*/ toIcon(Folder01Icon);
export const Funnel = /*#__PURE__*/ toIcon(FunnelIcon);
export const GitBranch = /*#__PURE__*/ toIcon(GitBranchIcon);
export const Globe = /*#__PURE__*/ toIcon(Globe02Icon);
export const Image = /*#__PURE__*/ toIcon(ImageIcon);
export const Lightbulb = /*#__PURE__*/ toIcon(IdeaIcon);
export const ListTodo = /*#__PURE__*/ toIcon(CheckListIcon);
export const LoaderCircle = /*#__PURE__*/ toIcon(Loading02Icon);
export const MessageCircleX = /*#__PURE__*/ toIcon(MessageCancel01Icon);
export const MessageSquareMore = /*#__PURE__*/ toIcon(Message01Icon);
export const Minus = /*#__PURE__*/ toIcon(MinusSignIcon);
export const MoreHorizontal = /*#__PURE__*/ toIcon(MoreHorizontalIcon);
export const NotebookPen = /*#__PURE__*/ toIcon(NoteEditIcon);
// Hugeicons draws these arrows opposite to their names (Close points right,
// Open points left), so the mapping is swapped to keep the visual direction correct.
export const PanelLeftClose = /*#__PURE__*/ toIcon(PanelLeftOpenIcon);
export const PanelLeftOpen = /*#__PURE__*/ toIcon(PanelLeftCloseIcon);
export const PanelsTopLeft = /*#__PURE__*/ toIcon(BrowserIcon);
export const Pencil = /*#__PURE__*/ toIcon(PencilIcon);
export const Plug = /*#__PURE__*/ toIcon(Plug01Icon);
export const Receipt = /*#__PURE__*/ toIcon(Invoice01Icon);
export const RefreshCw = /*#__PURE__*/ toIcon(RefreshIcon);
export const Search = /*#__PURE__*/ toIcon(Search01Icon);
export const SquareTerminal = /*#__PURE__*/ toIcon(ComputerTerminal01Icon);
export const Star = /*#__PURE__*/ toIcon(StarIcon);
export const Sun = /*#__PURE__*/ toIcon(SunIcon);
export const ChevronsUpDown = /*#__PURE__*/ toIcon(UnfoldMoreIcon);
export const Target = /*#__PURE__*/ toIcon(GoalIcon);
export const Trash2 = /*#__PURE__*/ toIcon(Delete02Icon);
export const UserRound = /*#__PURE__*/ toIcon(UserIcon);
export const Users = /*#__PURE__*/ toIcon(UserMultipleIcon);
export const Wrench = /*#__PURE__*/ toIcon(WrenchIcon);
export const X = /*#__PURE__*/ toIcon(Cancel01Icon);
export const XCircle = /*#__PURE__*/ toIcon(CancelCircleIcon);
