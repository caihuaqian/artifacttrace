//! Template and Skill API endpoints (HTTP)

export interface TaskTemplateSummary {
  id: string;
  name: string;
  description?: string;
  directory: string;
  agent?: string;
  exists: boolean;
}

export interface TaskTemplate {
  id: string;
  name: string;
  description?: string;
  directory: string;
  agent?: string;
  exists: boolean;
  context?: string[];
  skills?: string[];
  artifacts?: string[];
}

export interface SkillSummary {
  skill_id: string;
  name: string;
  description: string;
}

export interface Skill {
  skill_id: string;
  name: string;
  description: string;
  license?: string;
  compatibility?: string;
  metadata: Record<string, unknown>;
  allowed_tools: string[];
  skill_md_path?: string;
}

export interface InferredSkill {
  skill_id: string;
  reason: string;
  confidence: number;
  evidence?: string;
}

//! Templates
export async function templatesList(search?: string): Promise<TaskTemplateSummary[]> {
  const url = search ? `/api/templates?search=${encodeURIComponent(search)}` : '/api/templates';
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`Failed to list templates: ${response.statusText}`);
  }
  const data = await response.json();
  return data.templates || [];
}

export async function templatesGet(templateId: string): Promise<TaskTemplate> {
  const response = await fetch(`/api/templates/${encodeURIComponent(templateId)}`);
  if (!response.ok) {
    throw new Error(`Failed to get template: ${response.statusText}`);
  }
  return response.json();
}

export async function templatesCreate(params: {
  template_id: string;
  name: string;
  description: string;
  context?: string[];
  skills?: string[];
  artifacts?: string[];
}): Promise<TaskTemplate> {
  const response = await fetch('/api/templates', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(params),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to create template: ${response.statusText}`);
  }
  return response.json();
}

export async function templatesUpdate(templateId: string, params: {
  name: string;
  description: string;
  context?: string[];
  skills?: string[];
  artifacts?: string[];
}): Promise<TaskTemplate> {
  const response = await fetch(`/api/templates/${encodeURIComponent(templateId)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(params),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to update template: ${response.statusText}`);
  }
  return response.json();
}

export async function templatesDelete(templateId: string): Promise<{ success: boolean }> {
  const response = await fetch(`/api/templates/${encodeURIComponent(templateId)}`, {
    method: 'DELETE',
  });
  if (!response.ok) {
    throw new Error(`Failed to delete template: ${response.statusText}`);
  }
  const data = await response.json();
  return { success: data.deleted || false };
}

//! Skills
export async function skillsList(search?: string): Promise<SkillSummary[]> {
  const url = search ? `/api/skills?search=${encodeURIComponent(search)}` : '/api/skills';
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`Failed to list skills: ${response.statusText}`);
  }
  const data = await response.json();
  return data.skills || [];
}

export async function skillsGet(skillId: string): Promise<Skill> {
  const response = await fetch(`/api/skills/${encodeURIComponent(skillId)}`);
  if (!response.ok) {
    throw new Error(`Failed to get skill: ${response.statusText}`);
  }
  return response.json();
}

export async function skillsInfer(description: string, templateId?: string): Promise<{
  preset_skills: InferredSkill[];
  inferred_skills: InferredSkill[];
}> {
  const params = templateId
    ? { template_id: templateId, description }
    : { description };
  const response = await fetch('/api/skills/infer', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(params),
  });
  if (!response.ok) {
    throw new Error(`Failed to infer skills: ${response.statusText}`);
  }
  return response.json();
}