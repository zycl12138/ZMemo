import { mount } from 'svelte';
import { installFrontendDiagnostics } from '../../lib/ipc';
import '../../lib/skins/skins.css';
import './hub.css';
import PetHubApp from './PetHubApp.svelte';

installFrontendDiagnostics('hub');

const target = document.getElementById('app');
if (target) {
  mount(PetHubApp, { target });
}
