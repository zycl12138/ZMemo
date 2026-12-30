<script lang="ts">
  import { parseReleaseNotesMarkdown } from '../utils/releaseNotes';

  interface Props {
    markdown: string | null | undefined;
    compact?: boolean;
    emptyText?: string;
  }

  let {
    markdown,
    compact = false,
    emptyText = '本次为常规体验优化与稳定性提升。'
  }: Props = $props();

  const sections = $derived(parseReleaseNotesMarkdown(markdown));
</script>

{#if sections.length === 0}
  <p class="rn-empty" class:is-compact={compact}>{emptyText}</p>
{:else}
  <div class="rn-list" class:is-compact={compact}>
    {#each sections as sec, secIdx (`${secIdx}-${sec.title}`)}
      <section class="rn-card">
        <div class="rn-card-head">
          {#if sec.icon}
            <span class="rn-card-icon" aria-hidden="true">{sec.icon}</span>
          {/if}
          <h4 class="rn-card-title">{sec.title}</h4>
        </div>

        {#if sec.paragraphs.length > 0}
          <div class="rn-paras">
            {#each sec.paragraphs as para, pIdx (pIdx)}
              <p class="rn-para">
                {#each para as span, sIdx (sIdx)}
                  {#if span.kind === 'bold'}
                    <strong class="rn-bold">{span.text}</strong>
                  {:else if span.kind === 'code'}
                    <kbd class="rn-chip">{span.text}</kbd>
                  {:else}
                    {span.text}
                  {/if}
                {/each}
              </p>
            {/each}
          </div>
        {/if}

        {#if sec.bullets.length > 0}
          <ul class="rn-bullets">
            {#each sec.bullets as bullet, bIdx (bIdx)}
              <li class="rn-bullet">
                <span class="rn-dot" aria-hidden="true"></span>
                <span class="rn-bullet-text">
                  {#each bullet as span, sIdx (sIdx)}
                    {#if span.kind === 'bold'}
                      <strong class="rn-bold">{span.text}</strong>
                    {:else if span.kind === 'code'}
                      <kbd class="rn-chip">{span.text}</kbd>
                    {:else}
                      {span.text}
                    {/if}
                  {/each}
                </span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/each}
  </div>
{/if}

<style>
  .rn-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .rn-list.is-compact {
    gap: 6px;
  }

  .rn-card {
    padding: 9px 10px;
    border-radius: 10px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .rn-list.is-compact .rn-card {
    padding: 7px 9px;
    border-radius: 8px;
    gap: 5px;
  }

  .rn-card-head {
    display: flex;
    align-items: flex-start;
    gap: 6px;
  }

  .rn-card-icon {
    flex-shrink: 0;
    font-size: 13px;
    line-height: 1.35;
  }

  .rn-card-title {
    margin: 0;
    font-size: 12px;
    font-weight: 700;
    line-height: 1.4;
    color: var(--text-primary);
  }

  .rn-list.is-compact .rn-card-title {
    font-size: 11.5px;
  }

  .rn-paras {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rn-para {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.55;
    color: var(--text-secondary);
    word-break: break-word;
  }

  .rn-bullets {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .rn-bullet {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    font-size: 11.5px;
    line-height: 1.55;
    color: var(--text-secondary);
  }

  .rn-list.is-compact .rn-bullet {
    font-size: 11px;
    line-height: 1.5;
  }

  .rn-dot {
    width: 4px;
    height: 4px;
    border-radius: 999px;
    background: var(--accent);
    margin-top: 7px;
    flex-shrink: 0;
    opacity: 0.85;
  }

  .rn-bullet-text {
    flex: 1;
    min-width: 0;
    word-break: break-word;
  }

  .rn-bold {
    color: var(--text-primary);
    font-weight: 650;
  }

  .rn-chip {
    display: inline-block;
    padding: 0 5px;
    margin: 0 1px;
    border-radius: 5px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-primary);
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 10.5px;
    line-height: 1.55;
    vertical-align: baseline;
  }

  .rn-empty {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.55;
    color: var(--text-secondary);
  }

  .rn-empty.is-compact {
    font-size: 11px;
  }
</style>
