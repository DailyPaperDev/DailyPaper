import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "./App.vue";
import { router } from "./router";
import { initTooltipLayer } from "./domain/tooltip";
import "./styles.css";

initTooltipLayer();
const app = createApp(App);
app.use(createPinia());
app.use(router);
app.mount("#app");
