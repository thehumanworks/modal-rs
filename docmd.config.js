// docmd.config.js
module.exports = defineConfig({
  title: 'modal-rs',
  url: '',

  logo: {
    alt: 'modal-rs',
    href: '/',
  },

  src: 'docs',
  out: 'site',

  layout: {
    spa: true,
    header: { enabled: true },
    sidebar: {
      collapsible: true,
      defaultCollapsed: false,
    },
    optionsMenu: {
      position: 'sidebar-top',
      components: {
        search: true,
        themeSwitch: true,
        sponsor: null,
      }
    },
    footer: {
      style: 'minimal',
      content: 'modal-rs docs',
      branding: true,
    }
  },

  theme: {
    name: 'default',
    defaultMode: 'system',
    codeHighlight: true,
  },

  minify: true,
  autoTitleFromH1: true,
  copyCode: true,
  pageNavigation: true,

  navigation: [
    { title: 'Home', path: '/', icon: 'home' },
    {
      title: 'Architecture',
      icon: 'layers',
      children: [
        { title: 'System Map', path: 'architecture/ARCHITECTURE' },
      ],
    },
    {
      title: 'Design Docs',
      icon: 'book',
      children: [
        { title: 'Overview', path: 'design-docs/index' },
        { title: 'Core Beliefs', path: 'design-docs/core-beliefs' },
      ],
    },
    {
      title: 'Product Specs',
      icon: 'clipboard',
      children: [
        { title: 'Overview', path: 'product-specs/index' },
        { title: 'API Surface', path: 'product-specs/modal-rs-surface' },
      ],
    },
    {
      title: 'References',
      icon: 'link',
      children: [
        { title: 'Overview', path: 'references/index' },
        { title: 'Harness Engineering', path: 'references/harness-engineering' },
        { title: 'Modal SDK References', path: 'references/modal-sdk-references' },
      ],
    },
    {
      title: 'Quality',
      icon: 'check-circle',
      children: [
        { title: 'Quality Score', path: 'quality/QUALITY_SCORE' },
      ],
    },
    {
      title: 'Execution Plans',
      icon: 'list',
      children: [
        { title: 'Overview', path: 'exec-plans/README' },
        { title: 'Tech Debt Tracker', path: 'exec-plans/tech-debt-tracker' },
      ],
    },
  ],

  plugins: {
    search: {},
    mermaid: {},
  },
});
