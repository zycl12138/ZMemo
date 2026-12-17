import { mount } from 'svelte';
import { installFrontendDiagnostics } from '../../lib/ipc';
import '../../lib/skins/skins.css';
import ReminderApp from './ReminderApp.svelte';

installFrontendDiagnostics('reminder');

const target = document.getElementById('app');
if (target) {
  mount(ReminderApp, { target });
}
