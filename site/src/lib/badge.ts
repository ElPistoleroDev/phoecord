// Copy of the /badge page.
import type { Lang } from "../i18n";

interface Copy {
  title: string;
  /** Title of the browser tab and of a search result. */
  head: string;
  lead: string;
  steps: { title: string; text: string }[];
  button: string;
  privacy: string;
  more: string;
}

export const badge: Record<Lang, Copy> = {
  en: {
    title: "PhoeCord badge",
    head: "Get a PhoeCord badge",
    lead: "A small flame on your Discord profile that other PhoeCord users can see. Without PhoeCord nobody sees it, and your profile itself does not change.",
    steps: [
      { title: "Join our Discord server", text: "The button is below. If you are there already, it takes you to it." },
      { title: "Press Get my badge in #badges", text: "Our bot puts you on the list. Developers, contributors and bug hunters get their own badge by their role on the server." },
      { title: "Wait an hour or two", text: "PhoeCord looks for new badges once an hour. Yours is on your profile, beside Discord's own. Remove it in #badges takes it off again." },
    ],
    button: "Open our Discord server",
    privacy: "The list is public. It holds a code made from your user ID and the names of your badges, and only people who asked for a badge are on it.",
    more: "Privacy",
  },
  ru: {
    title: "Значок PhoeCord",
    head: "Как получить значок PhoeCord",
    lead: "Маленький огонёк в вашем профиле Discord, который видят другие пользователи PhoeCord. Без PhoeCord его не видно, а сам профиль не меняется.",
    steps: [
      { title: "Зайдите на наш сервер Discord", text: "Кнопка ниже. Если вы уже там, она просто его откроет." },
      { title: "Нажмите Get my badge в #badges", text: "Бот добавит вас в список. У разработчиков, контрибьюторов и охотников за багами свой значок, он выдаётся по роли на сервере." },
      { title: "Подождите час или два", text: "PhoeCord ищет новые значки раз в час. Ваш появится в профиле рядом со значками Discord. Кнопка Remove it в #badges убирает его." },
    ],
    button: "Открыть наш сервер Discord",
    privacy: "Список открытый. В нём код, полученный из вашего ID, и названия ваших значков. Есть в нём только те, кто сам попросил значок.",
    more: "Приватность",
  },
  tr: {
    title: "PhoeCord rozeti",
    head: "PhoeCord rozeti nasıl alınır",
    lead: "Discord profilinde, diğer PhoeCord kullanıcılarının gördüğü küçük bir alev. PhoeCord olmadan kimse görmez ve profilinin kendisi değişmez.",
    steps: [
      { title: "Discord sunucumuza katıl", text: "Düğme aşağıda. Zaten oradaysan sunucuyu açar." },
      { title: "#badges kanalında Get my badge düğmesine bas", text: "Botumuz seni listeye ekler. Geliştiriciler, katkıda bulunanlar ve hata avcıları sunucudaki rollerine göre kendi rozetlerini alır." },
      { title: "Bir iki saat bekle", text: "PhoeCord yeni rozetlere saatte bir bakar. Seninki profilinde, Discord'un rozetlerinin yanında görünür. #badges kanalındaki Remove it onu kaldırır." },
    ],
    button: "Discord sunucumuzu aç",
    privacy: "Liste herkese açıktır. İçinde kullanıcı kimliğinden üretilen bir kod ve rozetlerinin adları bulunur; listede yalnızca rozet isteyenler vardır.",
    more: "Gizlilik",
  },
};
