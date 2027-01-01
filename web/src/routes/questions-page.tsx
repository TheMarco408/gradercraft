/**
 * Questions: where an assignment is designed, with the PDF students get beside
 * it. Its answers and rubrics are on Answers & rubric.
 */
import { AnswerKeyEditor } from '@/components/answer-key-editor';
import { questionsRoute } from '@/router';

export default function QuestionsPage() {
  return (
    <AnswerKeyEditor data={questionsRoute.useLoaderData()} view="questions" />
  );
}
