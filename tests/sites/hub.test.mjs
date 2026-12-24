import { cases, go } from '../cases.mjs'

const hub = 'https://huggingface.co/'
const api = 'huggingface.co/api/'
const model = hub + 'Qwen/Qwen3-8B'
const file = '/resolve/main/model.safetensors?download=true'
const row = 'datasets/lab/test/viewer/default/train?row=9'

cases('Hugging Face', {
  'one model lookup covers the page, its files, Slack and the card': {
    web: {
      [api + 'models/Qwen/Qwen3-8B']: {
        private: false, id: 'Qwen/Qwen3-8B', likes: 1567, downloads: 5400000, pipeline_tag: 'text-generation',
        tags: ['license:apache-2.0', 'base_model:Qwen/Qwen3-8B-Base'], library_name: 'transformers',
        safetensors: { total: 8190735360, parameters: { BF16: 8190735360 } }
      }
    },
    [`click /hf/Qwen/Qwen3-8B${file}`]: model + file,
    [`click /${model}${file}`]: model + file,
    'card /huggingface.co/Qwen/Qwen3-8B': [
      /Qwen3-8B.*Qwen/, 'Text generation · Transformers · Safetensors · BF16 · Apache 2.0',
      '8.2B parameters · 5.4M downloads in 30 days · 1,567 likes'
    ],
    'discord /hf/Qwen/Qwen3-8B': [`[Model card](${model})`, `[Community](${model}/discussions)`, `[Base model](${model}-Base)`],
    [`discord /hf/Qwen/Qwen3-8B${file}`]: [`[Download file](${model}${file})`],
    'slack /hf/Qwen/Qwen3-8B': [/twitter:image https:\/\/sharing\.sh\/card\/[^ ]*\/hf\/Qwen\/Qwen3-8B\.png/, '5.4M downloads'],
    asks: { 'huggingface.co': 1 }
  },
  'a link to a dataset row opens that row': {
    web: { [api + 'datasets/lab/test']: { private: false, id: 'lab/test', description: 'Questions on public documents.' } },
    ['click /hf/' + row]: hub + row,
    ['discord /hf/' + row]: ['Questions on public documents.', hub + row]
  },
  'an abstract too long for Discord is whole in the page tags': {
    web: {
      [api + 'papers/2411.12345']: {
        id: '2411.12345', title: 'P', summary: '日本語 "A < B" *x* </script> '.repeat(120) + 'The end.'
      }
    },
    'discord /hf/papers/2411.12345': [/og:description [^]*The end\.\n/, '…', 'arxiv.org/pdf/2411.12345'],
    'slack /hf/papers/2411.12345': ['The end.']
  },
  'text the card cannot draw stays text': {
    web: { [api + 'spaces/lab/test']: { private: false, id: 'lab/test', cardData: { title: '測試空間' } } },
    'discord /hf/spaces/lab/test': ['測試空間', '!/card/']
  },
  'an old name leads to the new one, on Hugging Face only': {
    web: {
      [api + 'datasets/old']: go('/api/datasets/owner/new?expand=siblings', 307),
      [api + 'datasets/owner/new']: { private: false, id: 'owner/new' },
      [api + 'datasets/evil']: go('https://bad.example/api/datasets/owner/new', 307)
    },
    'card /hf/datasets/old': ['new · owner'],
    'discord /hf/datasets/evil': hub + 'datasets/evil',
    asks: { 'bad.example': 0 }
  },
  'what is private or missing sends the crawler to the original': {
    web: { [api + 'datasets/private']: { private: true, id: 'a/b' }, 'huggingface.co/*': 429 },
    'discord /hf/datasets/private': hub + 'datasets/private',
    'discord /hf/datasets/absent': hub + 'datasets/absent'
  }
})
