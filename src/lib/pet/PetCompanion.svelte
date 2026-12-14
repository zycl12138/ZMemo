<script lang="ts">
  import type { ConcreteSkinId } from '../skins/types';

  interface Props {
    petId: string;
    skinId: ConcreteSkinId;
    context: 'drawer' | 'sticky' | 'empty';
    interactive: boolean;
    sleeping: boolean;
  }

  let { petId, skinId, context, interactive, sleeping }: Props = $props();
</script>

<span hidden data-pet={petId} data-skin={skinId} data-ctx={context} data-interactive={interactive} data-sleeping={sleeping}></span>
