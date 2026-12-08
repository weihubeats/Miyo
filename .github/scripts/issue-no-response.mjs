/**
 * 判断一条 issue 是否在等反馈者。
 *
 * 维护者的回复只有在向对方要动作时才开始关单计时。
 * 评论里的 `/wait` 强制开始，`/keep` 强制取消。
 * 反馈者本人一回复就取消。仓库 owner 自己开的 issue 不参与。
 */

export const WAITING_LABEL = 'waiting-for-author';
export const STALE_LABEL = 'stale';
export const AUTO_CLOSED_LABEL = 'auto-closed';

export const LABEL_SPECS = [
  {
    name: WAITING_LABEL,
    color: 'fbca04',
    description: 'Maintainer is waiting for the reporter',
  },
  {
    name: STALE_LABEL,
    color: 'ededed',
    description: 'No recent feedback; will close if the silence continues',
  },
  {
    name: AUTO_CLOSED_LABEL,
    color: 'cfd3d7',
    description: 'Closed automatically after no response',
  },
];

const TEAM = new Set(['OWNER', 'MEMBER', 'COLLABORATOR']);

// 「请」单独出现会命中「请求 / 申请」。只认句首或标点后的「请」，并排除「请求」。
const ASK_PATTERN =
  /(?<![一-龥])请(?!求)|麻烦|升级到|更新到|试试|试一下|(?<!不)再试|反馈|日志|截图|发我|贴上来|\bplease\b|upgrade to|update to|screenshot|\blogs?\b|send me/iu;

function statusOf(error) {
  return error?.status ?? error?.response?.status;
}

function labelNames(issue) {
  return (issue.labels ?? []).map((label) =>
    typeof label === 'string' ? label : label.name,
  );
}

function endsWithQuestion(text) {
  const stripped = text.replace(/["')\]》」』\s。．.]+$/u, '');
  return /[?？吗]$/u.test(stripped);
}

/** @returns {'wait' | 'clear'} */
export function classify(body) {
  const text = String(body ?? '')
    .replace(/^\s+/u, '')
    .replace(/\s+$/u, '');
  if (!text) return 'clear';
  if (/(^|\s)\/keep\b/.test(text)) return 'clear';
  if (/(^|\s)\/wait\b/.test(text)) return 'wait';
  if (ASK_PATTERN.test(text) || endsWithQuestion(text)) return 'wait';
  return 'clear';
}

/**
 * @returns {'ignore' | 'author' | 'wait' | 'clear'}
 */
export function decide(input) {
  if (input.isPullRequest || input.isBot) return 'ignore';
  if (input.issueAuthorAssociation === 'OWNER') return 'ignore';
  if (input.commenter === input.issueAuthor) return 'author';
  if (!TEAM.has(input.commenterAssociation)) return 'ignore';
  return classify(input.commentBody);
}

/**
 * 用最后一条人类评论决定开放 issue 该不该挂 waiting 标签。
 * 机器人评论（含本工作流的提醒）不计入。
 */
export function decideFromThread(issue, comments) {
  if (issue.pull_request) return 'ignore';
  const last = lastHuman(comments);
  if (!last?.user?.login) return 'ignore';
  return decide({
    isPullRequest: false,
    isBot: false,
    issueAuthorAssociation: issue.author_association,
    issueAuthor: issue.user?.login,
    commenter: last.user.login,
    commenterAssociation: last.author_association,
    commentBody: last.body,
  });
}

function lastHuman(comments) {
  const human = (comments ?? []).filter((comment) => comment.user?.type !== 'Bot');
  return human.at(-1);
}

export async function ensureLabels(github, owner, repo) {
  for (const spec of LABEL_SPECS) {
    try {
      await github.rest.issues.getLabel({ owner, repo, name: spec.name });
    } catch (error) {
      if (statusOf(error) !== 404) throw error;
      await github.rest.issues.createLabel({ owner, repo, ...spec });
    }
  }
}

async function removeLabels(github, owner, repo, issueNumber, names) {
  for (const name of names) {
    try {
      await github.rest.issues.removeLabel({
        owner,
        repo,
        issue_number: issueNumber,
        name,
      });
    } catch (error) {
      if (statusOf(error) !== 404) throw error;
    }
  }
}

async function addLabels(github, owner, repo, issueNumber, names) {
  await github.rest.issues.addLabels({
    owner,
    repo,
    issue_number: issueNumber,
    labels: names,
  });
}

function commentInput(issue, comment) {
  return {
    isPullRequest: Boolean(issue.pull_request),
    isBot: comment.user?.type === 'Bot',
    issueAuthorAssociation: issue.author_association,
    issueAuthor: issue.user?.login,
    commenter: comment.user?.login,
    commenterAssociation: comment.author_association,
    commentBody: comment.body,
  };
}

export async function triageComment({ github, context, core }) {
  const issue = context.payload.issue;
  const comment = context.payload.comment;
  const action = decide(commentInput(issue, comment));
  core?.info?.(`#${issue.number}: ${action}`);
  if (action === 'ignore') return action;

  const { owner, repo } = context.repo;
  await ensureLabels(github, owner, repo);

  if (action === 'author') {
    const names = new Set(labelNames(issue));
    if (issue.state === 'closed' && names.has(AUTO_CLOSED_LABEL)) {
      await github.rest.issues.update({
        owner,
        repo,
        issue_number: issue.number,
        state: 'open',
        state_reason: 'reopened',
      });
    }
    await removeLabels(github, owner, repo, issue.number, [
      WAITING_LABEL,
      STALE_LABEL,
      AUTO_CLOSED_LABEL,
    ]);
    return action;
  }

  if (action === 'wait') {
    await addLabels(github, owner, repo, issue.number, [WAITING_LABEL]);
    await removeLabels(github, owner, repo, issue.number, [STALE_LABEL]);
    return action;
  }

  await removeLabels(github, owner, repo, issue.number, [WAITING_LABEL, STALE_LABEL]);
  return action;
}

export async function backfillOpenIssues({ github, context, core }) {
  const { owner, repo } = context.repo;
  await ensureLabels(github, owner, repo);
  const issues = await github.paginate(github.rest.issues.listForRepo, {
    owner,
    repo,
    state: 'open',
    per_page: 100,
  });

  const lines = [];
  let labeled = 0;
  for (const issue of issues) {
    if (issue.pull_request) continue;
    if (issue.author_association === 'OWNER') {
      lines.push(`#${issue.number} ignore`);
      continue;
    }
    const comments = await github.paginate(github.rest.issues.listComments, {
      owner,
      repo,
      issue_number: issue.number,
      per_page: 100,
    });
    const action = decideFromThread(issue, comments);
    const names = new Set(labelNames(issue));
    lines.push(`#${issue.number} ${action}`);

    if (action === 'wait' && !names.has(WAITING_LABEL)) {
      await addLabels(github, owner, repo, issue.number, [WAITING_LABEL]);
      labeled += 1;
    } else if (
      (action === 'clear' || action === 'author') &&
      (names.has(WAITING_LABEL) || names.has(STALE_LABEL))
    ) {
      await removeLabels(github, owner, repo, issue.number, [WAITING_LABEL, STALE_LABEL]);
    }
  }

  core?.info?.(lines.join('\n') || 'No open issues.');
  core?.summary?.addHeading('Issue no-response backfill');
  core?.summary?.addRaw(
    lines.length === 0
      ? 'No open issues.'
      : `${lines.join('\n')}\n\nNewly labeled: ${labeled}.`,
  );
  await core?.summary?.write();
  return { labeled, scanned: lines.length };
}
