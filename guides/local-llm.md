# Running a local AI model with GraderCraft

GraderCraft can read handwriting and suggest grades with a model that runs on
your own computer, so nothing about a student leaves it. GraderCraft does not
install, start or download that model for you. You set it up once, by hand,
and GraderCraft connects to it.

Be realistic about quality. Models small enough for a laptop read handwriting
and grade written answers noticeably worse than the large hosted assistants.
For most teachers the better route is an AI assistant working in a copy with
names and IDs taken out (the **AI assistant** page of an assignment). Choose a local model when nothing may leave
the computer.

## 1. Install Ollama

- **macOS:** download it from https://ollama.com/download, or `brew install ollama`.
- **Windows:** the installer from https://ollama.com/download.
- **Linux:** `curl -fsSL https://ollama.com/install.sh | sh`.

You need about 16 GB of RAM. Apple Silicon or a GPU makes it much faster.

## 2. Start it

The Ollama desktop app starts the server when it opens. Without the app, run:

```
ollama serve
```

and leave that window open. It answers on `http://127.0.0.1:11434`.

## 3. Download the model

GraderCraft's default reads handwriting and suggests grades (it needs several
GB of disk):

```
ollama pull qwen3.5:9b
```

Any other Ollama model that can read pictures works too.

## 4. Point GraderCraft at it

Open the **Setup** page, choose the local model and test it there. Reading and
grading handwriting with a local model has to be accepted on that page first,
because it is weaker at it.

If GraderCraft says the AI is not answering, start Ollama (step 2) and try again.
GraderCraft never starts Ollama itself.
