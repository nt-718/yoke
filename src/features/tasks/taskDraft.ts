import { launchFields, type LaunchFields } from "./taskLaunch";

export interface TaskDraft {
  title: string;
  objective: string;
  links: string;
  /** 起動の設定（DEC-20261205-task-agent-model-mode） */
  launch: LaunchFields;
  baseRevision: number;
  dirty: boolean;
}

export function taskDraft(task: any): TaskDraft {
  return {
    title: task.title, objective: task.objective,
    links: (task.artifactLinks ?? []).map((l: any) => l.url).join("\n"),
    launch: launchFields(task.launch),
    baseRevision: task.revision, dirty: false,
  };
}
