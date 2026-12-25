package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Cérémonies de remise des diplômes, côté personnel (socle 38, lot EX15 mobile ; EXA-440 à 452) ----------
// Sources : `ent-db/src/examens_ex15.rs` (`CeremonieVue`, `ListeImprimable`, `ReponsesCeremonie`) et `ent-api/src/examens_ex15.rs`
// (`GET` et `POST /examens/ceremonies`, `GET /examens/ceremonies/{id}/liste`, `GET /examens/ceremonies/{id}/reponses`,
// `POST /examens/ceremonies/{id}/etat`). Le secrétariat crée la cérémonie, suit les réponses en nombres, lit la liste des élèves qui
// peuvent y figurer, envoie les convocations, la marque tenue ou l'annule. Le serveur juge tout (droit `examens.session_gerer`) :
// la liste n'inclut jamais un élève opposé (R-EX29) ni un mineur sans accord, et ne dit pas pourquoi. L'invitation des élèves, les
// accords et les oppositions restent sur le web. Rien n'est gardé hors ligne (`/examens/`) ; aucun lien public (R-EX30).

@Serializable
data class CeremoniePersonnel(
    val id: String,
    val titre: String,
    val lieu: String? = null,
    @SerialName("a_lieu_le") val aLieuLe: String,
    val etat: String,
    val invites: Long = 0,
)

@Serializable
data class LigneCeremonie(@SerialName("eleve_id") val eleveId: String, val nom: String, val prenom: String)

/** `GET /examens/ceremonies/{id}/liste` : les élèves qui peuvent figurer sur la liste imprimable, et le nombre des autres. */
@Serializable
data class ListeCeremonie(
    @SerialName("ceremonie_id") val ceremonieId: String,
    val titre: String,
    @SerialName("a_lieu_le") val aLieuLe: String,
    val lignes: List<LigneCeremonie> = emptyList(),
    @SerialName("non_listes") val nonListes: Int = 0,
)

/** `GET /examens/ceremonies/{id}/reponses` : des nombres, aucune identité. */
@Serializable
data class ReponsesCeremonie(
    @SerialName("ceremonie_id") val ceremonieId: String,
    val etat: String,
    val invites: Long = 0,
    val confirmees: Long = 0,
    val declinees: Long = 0,
    val attendues: Long = 0,
    @SerialName("accords_manquants") val accordsManquants: Long = 0,
    val oppositions: Long = 0,
)

@Serializable
data class NouvelleCeremonieBody(val titre: String, val lieu: String? = null, @SerialName("a_lieu_le") val aLieuLe: String)

@Serializable
data class EtatCeremonieBody(val vers: String)

@Serializable
data class CeremonieCreee(val id: String)

/** Une transition d'état proposée : code envoyé au serveur, libellé du bouton, et phrase de confirmation (envoi aux familles, définitif). */
data class TransitionCeremonie(val vers: String, val libelle: String, val confirmation: String)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object CeremoniesPersonnel {
    const val TITRE_MAX = 160
    const val MENTION_WEB = "L'invitation des élèves, les accords des responsables et les oppositions se gèrent sur le web."

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm").withZone(PARIS)
    private val FORMAT_DATE: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy")
    private val FORMAT_HEURE: DateTimeFormatter = DateTimeFormatter.ofPattern("H:mm")

    val MODULE = Module("CEREMONIES_PERSONNEL", "Cérémonies de remise", 270, "calendrier")

    /** Gestion des examens uniquement : le serveur juge ; l'écran n'est qu'un affichage. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("examens.session_gerer") }

    fun dateHeure(iso: String): String = runCatching { FORMAT.format(Instant.parse(iso)) }.getOrDefault(iso)

    fun libelleEtat(e: String) = when (e) {
        "convoquee" -> "Convocations envoyées"
        "tenue" -> "Tenue"
        "annulee" -> "Annulée"
        else -> "En préparation"
    }

    /** Les prochaines d'abord, puis les passées ; les cérémonies closes (tenues, annulées) à la fin. */
    fun ordonner(l: List<CeremoniePersonnel>): List<CeremoniePersonnel> =
        l.sortedWith(compareBy<CeremoniePersonnel> { it.etat == "tenue" || it.etat == "annulee" }.thenBy { it.aLieuLe })

    fun detail(c: CeremoniePersonnel): String {
        val lieu = c.lieu?.takeIf { it.isNotBlank() }?.let { " · $it" } ?: ""
        val invites = if (c.invites == 1L) "1 invité" else "${c.invites} invités"
        return "${dateHeure(c.aLieuLe)}$lieu · $invites · ${libelleEtat(c.etat)}"
    }

    /** Ce que le secrétariat peut faire ensuite ; le serveur refuse tout autre passage. Rien après « tenue » ou « annulée ». */
    fun transitions(etat: String): List<TransitionCeremonie> = when (etat) {
        "preparee" -> listOf(
            TransitionCeremonie("convoquee", "Envoyer les convocations", "La convocation apparaîtra dans l'espace des familles invitées ; aucun message n'est envoyé automatiquement. Envoyer maintenant ?"),
            TransitionCeremonie("annulee", "Annuler la cérémonie", "L'annulation est définitive. Annuler la cérémonie ?"),
        )
        "convoquee" -> listOf(
            TransitionCeremonie("tenue", "Marquer comme tenue", "La cérémonie sera close et les réponses ne changeront plus. Confirmer ?"),
            TransitionCeremonie("annulee", "Annuler la cérémonie", "L'annulation est définitive. Elle apparaîtra dans l'espace des familles ; prévenez-les, aucun message n'est envoyé automatiquement. Annuler ?"),
        )
        else -> emptyList()
    }

    /** « 12 confirmées, 3 déclinées, 5 en attente ». */
    fun resumeReponses(r: ReponsesCeremonie): String =
        "${r.confirmees} confirmée(s), ${r.declinees} déclinée(s), ${r.attendues} en attente, sur ${r.invites} invité(s)"

    /** Ce qui bloque la liste : accords de responsables manquants, oppositions. Vide si rien à signaler. */
    fun pointsDAttention(r: ReponsesCeremonie): List<String> = buildList {
        if (r.accordsManquants > 0) add("${r.accordsManquants} élève(s) mineur(s) sans accord de responsable : absents de la liste")
        if (r.oppositions > 0) add("${r.oppositions} opposition(s) déposée(s) : absentes de la liste")
    }

    fun resumeListe(l: ListeCeremonie): String {
        val n = l.lignes.size
        val reste = if (l.nonListes > 0) " (${l.nonListes} non listé(s))" else ""
        return "$n élève(s) sur la liste$reste"
    }

    fun nomComplet(l: LigneCeremonie) = "${l.prenom} ${l.nom}"

    /** Erreur de saisie de la création, ou `null`. Date « jj/mm/aaaa », heure « hh:mm », à venir. */
    fun erreurCreation(titre: String, lieu: String, date: String, heure: String, maintenant: Instant = Instant.now()): String? = when {
        titre.isBlank() -> "Donne un titre à la cérémonie."
        titre.trim().length > TITRE_MAX || lieu.trim().length > TITRE_MAX -> "Le titre et le lieu tiennent en 160 caractères."
        instant(date, heure) == null -> "Date (jj/mm/aaaa) ou heure (hh:mm) illisible."
        instant(date, heure)!!.isBefore(maintenant) -> "La date de la cérémonie est déjà passée."
        else -> null
    }

    /** « 18/06/2027 » + « 15:00 » (heure de Paris) → instant UTC ; `null` si illisible. */
    fun instant(date: String, heure: String): Instant? = runCatching {
        LocalDateTime.of(LocalDate.parse(date.trim(), FORMAT_DATE), LocalTime.parse(heure.trim(), FORMAT_HEURE)).atZone(PARIS).toInstant()
    }.getOrNull()

    fun corpsCreation(titre: String, lieu: String, date: String, heure: String) =
        NouvelleCeremonieBody(titre.trim(), lieu.trim().ifEmpty { null }, instant(date, heure)!!.toString())

    /** Clés d'idempotence : le même geste rejoué après une coupure ne crée pas deux cérémonies ni deux envois. */
    fun intentionCreation(c: NouvelleCeremonieBody) = "exa-ceremonie-creer:${c.titre}:${c.aLieuLe}"
    fun intentionEtat(ceremonieId: String, vers: String) = "exa-ceremonie-etat:$ceremonieId:$vers"
}

suspend fun ApiClient.ceremoniesPersonnel(): List<CeremoniePersonnel> =
    get("/examens/ceremonies", ListSerializer(CeremoniePersonnel.serializer()))

suspend fun ApiClient.listeCeremonie(id: String): ListeCeremonie =
    get("/examens/ceremonies/${ApiClient.seg(id)}/liste", ListeCeremonie.serializer())

suspend fun ApiClient.reponsesCeremonie(id: String): ReponsesCeremonie =
    get("/examens/ceremonies/${ApiClient.seg(id)}/reponses", ReponsesCeremonie.serializer())

suspend fun ApiClient.creerCeremonie(corps: NouvelleCeremonieBody, cle: String? = null): CeremonieCreee =
    post("/examens/ceremonies", json.encodeToString(NouvelleCeremonieBody.serializer(), corps), CeremonieCreee.serializer(), cle = cle)

suspend fun ApiClient.changerEtatCeremonie(id: String, vers: String, cle: String? = null) {
    post("/examens/ceremonies/${ApiClient.seg(id)}/etat", json.encodeToString(EtatCeremonieBody.serializer(), EtatCeremonieBody(vers)), CorpsVide, cle = cle)
}
