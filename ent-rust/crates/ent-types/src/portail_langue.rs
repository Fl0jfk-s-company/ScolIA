//! Socle 29, lot P12 (POR-224, §14.2) : langue de l'interface des familles et des élèves.
//!
//! * Un seul dictionnaire, indexé par la phrase française : le serveur rend la page d'accueil et les titres neutres des
//!   tâches dans la langue choisie, le site traduit son menu, l'appli lit ce même dictionnaire (`GET /portail/langue`).
//! * **Une phrase inconnue reste en français**, jamais une clé technique. Les pièces juridiques, les décisions et ce
//!   qu'écrivent les personnes (annonces, messages) ne sont jamais traduits ici.
//! * Traductions d'aide, à faire relire par une personne de langue maternelle avant une ouverture large.

use crate::afaire::{AFaire, ActionTache};
use crate::portail::PortailAujourdhui;
use crate::portail_perso::LangueDto;

/// (code, nom dans la langue, écriture de droite à gauche).
pub const LANGUES: [(&str, &str, bool); 7] = [
    ("fr", "Français", false),
    ("en", "English", false),
    ("ar", "العربية", true),
    ("es", "Español", false),
    ("pt", "Português", false),
    ("tr", "Türkçe", false),
    ("uk", "Українська", false),
];

pub fn langue_connue(code: &str) -> bool {
    LANGUES.iter().any(|(c, _, _)| *c == code)
}

pub fn droite_a_gauche(code: &str) -> bool {
    LANGUES.iter().any(|(c, _, d)| *c == code && *d)
}

pub fn langues() -> Vec<LangueDto> {
    LANGUES
        .iter()
        .map(|(c, n, d)| LangueDto {
            code: (*c).into(),
            nom: (*n).into(),
            droite_a_gauche: *d,
        })
        .collect()
}

/// Français, puis anglais, arabe, espagnol, portugais, turc, ukrainien. Trié par phrase française.
#[rustfmt::skip]
const PHRASES: &[[&str; 7]] = &[
    ["Absence à justifier", "Absence to explain", "غياب يحتاج إلى تبرير", "Ausencia por justificar", "Falta por justificar", "Açıklanacak devamsızlık", "Пропуск, який треба пояснити"],
    ["Absences", "Absences", "الغيابات", "Ausencias", "Faltas", "Devamsızlıklar", "Пропуски"],
    ["Activités", "Activities", "الأنشطة", "Actividades", "Atividades", "Etkinlikler", "Гуртки"],
    ["Afficher le détail", "Show details", "إظهار التفاصيل", "Mostrar el detalle", "Mostrar o detalhe", "Ayrıntıyı göster", "Показати подробиці"],
    ["Afficher les notes", "Show the grades", "إظهار العلامات", "Mostrar las notas", "Mostrar as notas", "Notları göster", "Показати оцінки"],
    ["Afficher mes notes", "Show my grades", "إظهار علاماتي", "Mostrar mis notas", "Mostrar as minhas notas", "Notlarımı göster", "Показати мої оцінки"],
    ["Aide", "Help", "المساعدة", "Ayuda", "Ajuda", "Yardım", "Допомога"],
    ["Aucun enfant n'est rattaché à votre compte", "No child is linked to your account", "لا يوجد طفل مرتبط بحسابك", "Ningún hijo está vinculado a su cuenta", "Nenhuma criança está associada à sua conta", "Hesabınıza bağlı çocuk yok", "До вашого облікового запису не прив'язано жодної дитини"],
    ["Aucun message non lu", "No unread messages", "لا رسائل غير مقروءة", "No hay mensajes sin leer", "Nenhuma mensagem por ler", "Okunmamış mesaj yok", "Немає непрочитаних повідомлень"],
    ["Aucun rappel", "No reminders", "لا تذكيرات", "Ningún recordatorio", "Nenhum lembrete", "Hatırlatma yok", "Немає нагадувань"],
    ["Aucune annonce pour le moment", "No news at the moment", "لا إعلانات حاليًا", "No hay noticias por ahora", "Nenhum anúncio de momento", "Şu anda duyuru yok", "Наразі оголошень немає"],
    ["Aucune sortie annoncée", "No trip announced", "لا رحلات معلنة", "Ninguna salida anunciada", "Nenhuma visita anunciada", "Duyurulan gezi yok", "Екскурсій не заплановано"],
    ["Aujourd'hui", "Today", "اليوم", "Hoy", "Hoje", "Bugün", "Сьогодні"],
    ["Aujourd'hui modifié", "Changes today", "تغييرات اليوم", "Cambios de hoy", "Alterações de hoje", "Bugünkü değişiklikler", "Зміни сьогодні"],
    ["Autorisation ou réponse à donner", "Permission or reply needed", "إذن أو رد مطلوب", "Autorización o respuesta pendiente", "Autorização ou resposta a dar", "Verilecek izin veya yanıt", "Потрібен дозвіл або відповідь"],
    ["Autorisations et consentements", "Permissions and consents", "الأذونات والموافقات", "Autorizaciones y consentimientos", "Autorizações e consentimentos", "İzinler ve onaylar", "Дозволи та згоди"],
    ["Autorisations à signer", "Permissions to sign", "أذونات للتوقيع", "Autorizaciones por firmar", "Autorizações por assinar", "İmzalanacak izinler", "Дозволи на підпис"],
    ["Bonjour", "Hello", "مرحبًا", "Hola", "Olá", "Merhaba", "Вітаємо"],
    ["C'est la rentrée.", "It is the start of the school year.", "إنها بداية السنة الدراسية.", "Empieza el curso.", "É o início das aulas.", "Okullar açılıyor.", "Починається навчальний рік."],
    ["C'est les vacances.", "It is the school holidays.", "إنها العطلة.", "Es época de vacaciones.", "Estamos de férias.", "Tatildeyiz.", "Зараз канікули."],
    ["Changements d'EDT", "Timetable changes", "تغييرات الجدول", "Cambios de horario", "Alterações ao horário", "Program değişiklikleri", "Зміни розкладу"],
    ["Compte", "Account", "الحساب", "Cuenta", "Conta", "Hesap", "Обліковий запис"],
    ["Conventions de stage", "Internship agreements", "اتفاقيات التدريب", "Convenios de prácticas", "Protocolos de estágio", "Staj sözleşmeleri", "Договори про практику"],
    ["Dernières notes", "Latest grades", "آخر العلامات", "Últimas notas", "Últimas notas", "Son notlar", "Останні оцінки"],
    ["Des absences attendent un motif", "Some absences need a reason", "غيابات تحتاج إلى سبب", "Hay ausencias sin justificar", "Há faltas à espera de justificação", "Bazı devamsızlıklar için neden bekleniyor", "Деякі пропуски потребують пояснення"],
    ["Discipline", "Discipline", "الانضباط", "Disciplina", "Disciplina", "Disiplin", "Дисципліна"],
    ["Document à signer", "Document to sign", "وثيقة للتوقيع", "Documento por firmar", "Documento por assinar", "İmzalanacak belge", "Документ на підпис"],
    ["Donner le motif", "Give the reason", "ذكر السبب", "Dar el motivo", "Indicar o motivo", "Nedeni bildir", "Вказати причину"],
    ["Détail masqué.", "Details hidden.", "التفاصيل مخفية.", "Detalle oculto.", "Detalhe oculto.", "Ayrıntı gizli.", "Подробиці приховано."],
    ["Emploi du temps", "Timetable", "الجدول الدراسي", "Horario", "Horário", "Ders programı", "Розклад"],
    ["Examens", "Exams", "الامتحانات", "Exámenes", "Exames", "Sınavlar", "Іспити"],
    ["Factures", "Invoices", "الفواتير", "Facturas", "Faturas", "Faturalar", "Рахунки"],
    ["Faire une demande", "Make a request", "تقديم طلب", "Hacer una solicitud", "Fazer um pedido", "Talepte bulun", "Подати запит"],
    ["Fiche de rentrée à remplir", "Start-of-year form to fill in", "استمارة بداية السنة للتعبئة", "Ficha de inicio de curso por rellenar", "Ficha de início do ano a preencher", "Doldurulacak yıl başı formu", "Анкета на початок року для заповнення"],
    ["Formulaires à remplir", "Forms to fill in", "استمارات للتعبئة", "Formularios por rellenar", "Formulários a preencher", "Doldurulacak formlar", "Форми для заповнення"],
    ["Informations", "News", "معلومات", "Información", "Informações", "Bilgiler", "Новини"],
    ["Les notes s'affichent à votre demande.", "Grades are shown only when you ask.", "تظهر العلامات عند طلبك.", "Las notas se muestran cuando usted lo pide.", "As notas aparecem quando as pedir.", "Notlar yalnızca siz isteyince gösterilir.", "Оцінки показуються лише на ваш запит."],
    ["Liens utiles", "Useful links", "روابط مفيدة", "Enlaces útiles", "Ligações úteis", "Yararlı bağlantılar", "Корисні посилання"],
    ["Lire les informations", "Read the news", "قراءة الأخبار", "Leer las noticias", "Ler as informações", "Haberleri oku", "Читати новини"],
    ["Ma journée", "My day", "يومي", "Mi día", "O meu dia", "Günüm", "Мій день"],
    ["Masquer le détail", "Hide details", "إخفاء التفاصيل", "Ocultar el detalle", "Ocultar o detalhe", "Ayrıntıyı gizle", "Приховати подробиці"],
    ["Menus de la cantine", "Canteen menus", "قوائم طعام المطعم", "Menús del comedor", "Ementas da cantina", "Yemekhane menüleri", "Меню їдальні"],
    ["Mes coordonnées", "My contact details", "بيانات الاتصال الخاصة بي", "Mis datos de contacto", "Os meus contactos", "İletişim bilgilerim", "Мої контакти"],
    ["Mes demandes", "My requests", "طلباتي", "Mis solicitudes", "Os meus pedidos", "Taleplerim", "Мої запити"],
    ["Mes documents", "My documents", "وثائقي", "Mis documentos", "Os meus documentos", "Belgelerim", "Мої документи"],
    ["Mes informations", "My details", "معلوماتي", "Mis datos", "Os meus dados", "Bilgilerim", "Мої дані"],
    ["Mes notes", "My grades", "علاماتي", "Mis notas", "As minhas notas", "Notlarım", "Мої оцінки"],
    ["Mes rappels", "My reminders", "تذكيراتي", "Mis recordatorios", "Os meus lembretes", "Hatırlatmalarım", "Мої нагадування"],
    ["Messages", "Messages", "الرسائل", "Mensajes", "Mensagens", "Mesajlar", "Повідомлення"],
    ["Mon accueil", "My home page", "صفحتي الرئيسية", "Mi página de inicio", "A minha página inicial", "Ana sayfam", "Моя головна сторінка"],
    ["Mon agenda", "My calendar", "تقويمي", "Mi agenda", "A minha agenda", "Takvimim", "Мій календар"],
    ["Mon cahier", "My notebook", "دفتري", "Mi cuaderno", "O meu caderno", "Defterim", "Мій зошит"],
    ["Mon orientation", "My school guidance", "توجيهي المدرسي", "Mi orientación", "A minha orientação", "Yönlendirmem", "Моя профорієнтація"],
    ["Mot du carnet à signer", "Note to sign", "ملاحظة للتوقيع", "Nota por firmar", "Recado por assinar", "İmzalanacak not", "Запис на підпис"],
    ["Notes", "Grades", "العلامات", "Notas", "Notas", "Notlar", "Оцінки"],
    ["Notifications", "Notifications", "الإشعارات", "Notificaciones", "Notificações", "Bildirimler", "Сповіщення"],
    ["Ouvrage du CDI à rendre", "Library book to return", "كتاب يجب إعادته إلى المكتبة", "Libro de la biblioteca por devolver", "Livro da biblioteca a devolver", "Kütüphaneye geri verilecek kitap", "Треба повернути книгу до бібліотеки"],
    ["Ouvrir la messagerie", "Open messages", "فتح الرسائل", "Abrir los mensajes", "Abrir as mensagens", "Mesajları aç", "Відкрити повідомлення"],
    ["Pas de cours aujourd'hui", "No lessons today", "لا دروس اليوم", "Hoy no hay clase", "Hoje não há aulas", "Bugün ders yok", "Сьогодні немає уроків"],
    ["Prélèvement rejeté : paiement à régulariser", "Direct debit rejected: payment needed", "رُفض الاقتطاع: يجب تسوية الدفع", "Recibo rechazado: pago por regularizar", "Débito rejeitado: pagamento a regularizar", "Otomatik ödeme reddedildi: ödeme gerekli", "Платіж відхилено: потрібна оплата"],
    ["Période d'examens.", "Exam period.", "فترة الامتحانات.", "Época de exámenes.", "Época de exames.", "Sınav dönemi.", "Період іспитів."],
    ["Raccourcis", "Shortcuts", "اختصارات", "Accesos directos", "Atalhos", "Kısayollar", "Швидкий доступ"],
    ["Rendez-vous", "Appointments", "المواعيد", "Citas", "Reuniões", "Randevular", "Зустрічі"],
    ["Rendez-vous à prendre", "Appointment to book", "موعد يجب حجزه", "Cita por reservar", "Reunião a marcar", "Alınacak randevu", "Треба записатися на зустріч"],
    ["Rentrée", "Back to school", "العودة إلى المدرسة", "Vuelta al colegio", "Regresso às aulas", "Okul açılışı", "Початок навчання"],
    ["Rien à faire pour l'instant", "Nothing to do for now", "لا شيء مطلوب الآن", "Nada pendiente por ahora", "Nada a fazer por agora", "Şimdilik yapılacak bir şey yok", "Наразі нічого робити не потрібно"],
    ["Réinscription", "Re-enrolment", "إعادة التسجيل", "Reinscripción", "Renovação de matrícula", "Kayıt yenileme", "Повторний запис"],
    ["Réinscription à confirmer", "Re-enrolment to confirm", "إعادة تسجيل يجب تأكيدها", "Reinscripción por confirmar", "Matrícula a confirmar", "Onaylanacak kayıt yenileme", "Треба підтвердити повторний запис"],
    ["Santé", "Health", "الصحة", "Salud", "Saúde", "Sağlık", "Здоров'я"],
    ["Signaler un problème", "Report a problem", "الإبلاغ عن مشكلة", "Informar de un problema", "Comunicar um problema", "Sorun bildir", "Повідомити про проблему"],
    ["Signer", "Sign", "توقيع", "Firmar", "Assinar", "İmzala", "Підписати"],
    ["Sortie à venir", "Upcoming school trip", "رحلة مدرسية قادمة", "Próxima salida escolar", "Próxima visita escolar", "Yaklaşan okul gezisi", "Найближча екскурсія"],
    ["Sorties", "School trips", "الرحلات المدرسية", "Salidas", "Visitas de estudo", "Geziler", "Екскурсії"],
    ["Tes notes s'affichent à ta demande.", "Your grades are shown only when you ask.", "تظهر علاماتك عند طلبك.", "Tus notas se muestran cuando lo pides.", "As tuas notas aparecem quando as pedires.", "Notların yalnızca sen isteyince gösterilir.", "Твої оцінки показуються лише на твій запит."],
    ["Travail à faire", "Homework", "الواجبات المدرسية", "Deberes", "Trabalhos de casa", "Ödevler", "Домашнє завдання"],
    ["Vacances", "School holidays", "العطلة", "Vacaciones", "Férias", "Tatil", "Канікули"],
    ["Voici votre journée.", "Here is your day.", "هذا يومك.", "Este es su día.", "Eis o seu dia.", "İşte gününüz.", "Ось ваш день."],
    ["Voir et traiter", "View and complete", "عرض وإنجاز", "Ver y resolver", "Ver e tratar", "Gör ve tamamla", "Переглянути й виконати"],
    ["Voir la sortie", "View the trip", "عرض الرحلة", "Ver la salida", "Ver a visita", "Geziyi gör", "Переглянути екскурсію"],
    ["Voir les absences", "View absences", "عرض الغيابات", "Ver las ausencias", "Ver as faltas", "Devamsızlıkları gör", "Переглянути пропуски"],
    ["Voir mes rappels", "View my reminders", "عرض تذكيراتي", "Ver mis recordatorios", "Ver os meus lembretes", "Hatırlatmalarımı gör", "Переглянути мої нагадування"],
    ["Voir mon agenda", "View my calendar", "عرض تقويمي", "Ver mi agenda", "Ver a minha agenda", "Takvimimi gör", "Переглянути мій календар"],
    ["Votre journée est modifiée aujourd'hui.", "Your day has changed today.", "تغيّر برنامج يومك اليوم.", "Su día ha cambiado hoy.", "O seu dia foi alterado hoje.", "Bugünkü programınız değişti.", "Сьогодні ваш день змінено."],
    ["absence à justifier", "absence to explain", "غياب يحتاج إلى تبرير", "ausencia por justificar", "falta por justificar", "açıklanacak devamsızlık", "пропуск, який треба пояснити"],
    ["absences à justifier", "absences to explain", "غيابات تحتاج إلى تبرير", "ausencias por justificar", "faltas por justificar", "açıklanacak devamsızlık", "пропусків, які треба пояснити"],
    ["autre démarche", "other task", "إجراء آخر", "otro trámite", "outro procedimento", "diğer işlem", "інша справа"],
    ["autres démarches", "other tasks", "إجراءات أخرى", "otros trámites", "outros procedimentos", "diğer işlem", "інших справ"],
    ["chose à faire", "thing to do", "مهمة مطلوبة", "cosa pendiente", "coisa a fazer", "yapılacak iş", "справа"],
    ["choses à faire", "things to do", "مهام مطلوبة", "cosas pendientes", "coisas a fazer", "yapılacak iş", "справ"],
    ["conversation non lue", "unread conversation", "محادثة غير مقروءة", "conversación sin leer", "conversa por ler", "okunmamış yazışma", "непрочитана розмова"],
    ["conversations non lues", "unread conversations", "محادثات غير مقروءة", "conversaciones sin leer", "conversas por ler", "okunmamış yazışma", "непрочитаних розмов"],
    ["cours aujourd'hui", "lessons today", "دروس اليوم", "clases hoy", "aulas hoje", "bugünkü ders", "уроків сьогодні"],
    ["document à signer", "document to sign", "وثيقة للتوقيع", "documento por firmar", "documento por assinar", "imzalanacak belge", "документ на підпис"],
    ["documents à signer", "documents to sign", "وثائق للتوقيع", "documentos por firmar", "documentos por assinar", "imzalanacak belge", "документів на підпис"],
    ["mot du carnet à signer", "note to sign", "ملاحظة للتوقيع", "nota por firmar", "recado por assinar", "imzalanacak not", "запис на підпис"],
    ["mots du carnet à signer", "notes to sign", "ملاحظات للتوقيع", "notas por firmar", "recados por assinar", "imzalanacak not", "записів на підпис"],
    ["rappel à faire", "reminder to do", "تذكير للإنجاز", "recordatorio pendiente", "lembrete por fazer", "yapılacak hatırlatma", "нагадування"],
    ["rappels à faire", "reminders to do", "تذكيرات للإنجاز", "recordatorios pendientes", "lembretes por fazer", "yapılacak hatırlatma", "нагадувань"],
    ["À faire", "To do", "المهام المطلوبة", "Pendiente", "A fazer", "Yapılacaklar", "До виконання"],
    ["À la une", "Latest news", "آخر الأخبار", "Últimas noticias", "Destaques", "Son haberler", "Головне"],
    ["Évaluations", "Assessments", "التقييمات", "Evaluaciones", "Avaliações", "Değerlendirmeler", "Оцінювання"],
];

/// Traduction exacte d'une phrase ; `None` si elle n'est pas au dictionnaire ou si la langue est le français.
pub fn traduction(langue: &str, fr: &str) -> Option<&'static str> {
    let i = LANGUES.iter().position(|(c, _, _)| *c == langue)?;
    if i == 0 {
        return None;
    }
    let n = PHRASES.binary_search_by(|l| l[0].cmp(fr)).ok()?;
    Some(PHRASES[n][i])
}

/// Traduit une phrase composée par le serveur : phrase entière, « 3 absences à justifier » (le nombre est gardé) ou
/// « Document à signer — Léa » (la suite, écrite par personne, est gardée telle quelle).
pub fn traduire(langue: &str, fr: &str) -> String {
    if let Some(t) = traduction(langue, fr) {
        return t.to_string();
    }
    let chiffres = fr.chars().take_while(char::is_ascii_digit).count();
    if chiffres > 0 {
        if let Some(t) = fr[chiffres..]
            .strip_prefix(' ')
            .and_then(|r| traduction(langue, r))
        {
            return format!("{} {t}", &fr[..chiffres]);
        }
    }
    if let Some((debut, suite)) = fr.split_once(" — ") {
        if let Some(t) = traduction(langue, debut) {
            return format!("{t} — {suite}");
        }
    }
    fr.to_string()
}

/// Dictionnaire d'une langue, pour l'appli : couples (phrase française, traduction).
pub fn dictionnaire(langue: &str) -> Vec<(String, String)> {
    PHRASES
        .iter()
        .filter_map(|l| traduction(langue, l[0]).map(|t| (l[0].to_string(), t.to_string())))
        .collect()
}

fn sur_place(langue: &str, s: &mut String) {
    *s = traduire(langue, s);
}

/// Traduit les phrases de ScolIA dans une page d'accueil ; les titres d'annonces, noms de matières et textes écrits
/// par l'établissement restent tels quels.
pub fn traduire_page(langue: &str, page: &mut PortailAujourdhui) {
    page.langue = langue.to_string();
    if langue == "fr" {
        return;
    }
    for t in &mut page.tuiles {
        sur_place(langue, &mut t.titre);
        // Le titre d'une sortie ou d'une annonce est écrit par l'établissement.
        if let Some(p) = &mut t.principal {
            sur_place(langue, p);
        }
        if t.code != "annonces.une" {
            for l in &mut t.lignes {
                sur_place(langue, &mut l.libelle);
            }
        }
        if let Some(a) = &mut t.action {
            sur_place(langue, &mut a.libelle);
        }
    }
}

pub fn traduire_a_faire(langue: &str, liste: &mut AFaire) {
    if langue == "fr" {
        return;
    }
    let groupes = liste.groupes.iter_mut().flat_map(|g| g.taches.iter_mut());
    for t in liste.taches.iter_mut().chain(groupes) {
        sur_place(langue, &mut t.titre);
        match &mut t.action {
            Some(ActionTache::Carte { libelle } | ActionTache::Lien { libelle, .. }) => {
                sur_place(langue, libelle);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionnaire_complet_et_trie() {
        assert!(PHRASES.windows(2).all(|w| w[0][0] < w[1][0]), "à trier");
        for l in PHRASES {
            assert!(l.iter().all(|x| !x.trim().is_empty()), "{}", l[0]);
        }
        assert_eq!(dictionnaire("uk").len(), PHRASES.len());
        assert!(dictionnaire("fr").is_empty());
    }

    #[test]
    fn une_phrase_inconnue_reste_en_francais() {
        assert_eq!(traduire("en", "Réunion du 4"), "Réunion du 4");
        assert_eq!(traduire("xx", "Messages"), "Messages");
        assert_eq!(traduire("fr", "À faire"), "À faire");
    }

    #[test]
    fn le_nombre_et_la_suite_sont_gardes() {
        assert_eq!(
            traduire("en", "3 absences à justifier"),
            "3 absences to explain"
        );
        assert_eq!(
            traduire("es", "Document à signer — Léa"),
            "Documento por firmar — Léa"
        );
        // Un nom d'élève n'est jamais pris pour une phrase.
        assert_eq!(traduire("en", "Notes"), "Grades");
    }

    #[test]
    fn l_arabe_s_ecrit_de_droite_a_gauche() {
        assert!(droite_a_gauche("ar"));
        assert!(!droite_a_gauche("tr"));
        assert_eq!(langues().len(), 7);
    }
}
