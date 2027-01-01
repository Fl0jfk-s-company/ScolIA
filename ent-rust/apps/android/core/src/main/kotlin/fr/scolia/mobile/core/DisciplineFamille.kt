package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Vie scolaire de l'enfant, côté famille (socle 20 : discipline D2, D3, D8) ----------
// Sources : `ent-db/src/discipline_d2.rs` (`PunitionFamille`), `discipline_d3.rs` (`ProcedureFamille`, `SanctionFamille`),
// `discipline_d8.rs` (`SuiviFamille`). Écritures, toujours après confirmation : **contester une punition** et **déposer des observations
// de défense** (ou demander un rendez-vous) dans une procédure, par la famille ou l'élève destinataire ; signer une entrée de suivi et
// ouvrir une pièce (passkey) se font sur le web (D-003). Le serveur juge le délai et le droit ; le mobile ne contourne rien. Le serveur ne rend que
// la part de l'enfant, avec les états en mots simples ; il refuse sans le droit `peut_voir_vs` du lien. Rien en cache hors ligne.

@Serializable
data class PunitionFamille(
    val id: String,
    val numero: String = "",
    @SerialName("type_libelle") val typeLibelle: String,
    val motif: String = "",
    val travail: String? = null,
    /** Date ISO `2026-12-18`. */
    val echeance: String? = null,
    /** Instant UTC. */
    @SerialName("donnee_le") val donneeLe: String,
    @SerialName("etat_libelle") val etatLibelle: String = "",
    @SerialName("retenue_debut") val retenueDebut: String? = null,
    @SerialName("retenue_fin") val retenueFin: String? = null,
    @SerialName("retenue_lieu") val retenueLieu: String? = null,
    val reponse: String? = null,
    /** La famille peut encore contester (jugé par le serveur). */
    val contestable: Boolean = false,
    @SerialName("contestation_en_cours") val contestationEnCours: Boolean = false,
)

@Serializable
data class ContesterBody(val texte: String)

@Serializable
data class ContestationPunition(val id: String, val echeance: String)

@Serializable
data class SanctionDisciplinaire(
    val libelle: String,
    @SerialName("duree_jours") val dureeJours: Int? = null,
    val debut: String? = null,
    val fin: String? = null,
    @SerialName("decision_le") val decisionLe: String = "",
    @SerialName("recours_jusqu_au") val recoursJusquAu: String? = null,
)

@Serializable
data class ProcedureFamille(
    val id: String,
    val numero: String = "",
    /** Déjà en mots simples. */
    val etat: String,
    val qualite: String = "",
    @SerialName("faits_reproches") val faitsReproches: String? = null,
    @SerialName("fin_delai_defense") val finDelaiDefense: String? = null,
    @SerialName("decision_possible_le") val decisionPossibleLe: String? = null,
    @SerialName("peut_deposer") val peutDeposer: Boolean = false,
    /** Ce que l'appelant a déjà déposé dans cette procédure (jamais ce que d'autres ont déposé). */
    @SerialName("mes_observations") val mesObservations: List<ObservationDeposee> = emptyList(),
    val sanction: SanctionDisciplinaire? = null,
)

/** Observation de défense déjà versée au dossier (`DefenseVue` : seuls les champs affichés). */
@Serializable
data class ObservationDeposee(
    val id: String,
    /** `ecrite` ou `rendez_vous_demande`. */
    val nature: String,
    val texte: String? = null,
    /** Instant UTC du dépôt, daté par le serveur. */
    @SerialName("cree_le") val creeLe: String = "",
)

/** Corps de `POST /discipline/procedures/{id}/observations`. */
@Serializable
data class DepotObservationsBody(val nature: String, val texte: String)

@Serializable
data class EntreeSuiviFamille(
    val nature: String,
    @SerialName("tenue_le") val tenueLe: String,
    val texte: String = "",
    @SerialName("signe_eleve_le") val signeEleveLe: String? = null,
    @SerialName("signe_representant_le") val signeRepresentantLe: String? = null,
)

@Serializable
data class SuiviFamille(
    val numero: String = "",
    val motif: String,
    @SerialName("ouvert_le") val ouvertLe: String,
    @SerialName("en_cours") val enCours: Boolean = true,
    @SerialName("referent_nom") val referentNom: String? = null,
    val entrees: List<EntreeSuiviFamille> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object DisciplineFamille {
    const val PREFIXE_CHEMINS = "/discipline/"

    const val MENTION_WEB = "Signer une entrée de suivi et ouvrir les pièces se font sur le web."

    const val SANS_DROIT = "Vous n'avez pas accès à la vie scolaire de cet enfant."

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy").withZone(PARIS)
    private val HEURE: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm").withZone(PARIS)

    private fun instant(iso: String?): Instant? = iso?.let { runCatching { Instant.parse(it) }.getOrNull() }

    /** `2026-12-18` → `18/12/2026` ; la chaîne d'origine si elle est illisible. */
    fun date(iso: String): String {
        val d = iso.take(10).split('-')
        return if (d.size == 3) "${d[2]}/${d[1]}/${d[0]}" else iso
    }

    /** `motif_absence` → « Motif absence » (codes serveur affichables sans libellé dédié). */
    fun lisible(code: String): String = code.replace('_', ' ').trim().replaceFirstChar { it.uppercase() }

    /** La famille ne peut lire que si le lien porte le droit de voir la vie scolaire. */
    fun peutLire(e: EnfantFamille) = e.peutVoirVs

    fun ordonnerPunitions(l: List<PunitionFamille>) = l.sortedByDescending { instant(it.donneeLe) ?: Instant.EPOCH }

    fun detailPunition(p: PunitionFamille): String {
        val jour = instant(p.donneeLe)?.let { JOUR.format(it) } ?: p.donneeLe
        return listOf("Donnée le $jour", p.etatLibelle).filter { it.isNotBlank() }.joinToString(" · ")
    }

    fun complementsPunition(p: PunitionFamille): List<String> = buildList {
        p.motif.trim().takeIf { it.isNotEmpty() }?.let { add(it) }
        val d = instant(p.retenueDebut)
        val f = instant(p.retenueFin)
        if (d != null) {
            val lieu = p.retenueLieu?.trim()?.takeIf { it.isNotEmpty() }?.let { ", $it" }.orEmpty()
            val fin = f?.let { " à ${HEURE.format(it)}" }.orEmpty()
            add("Retenue le ${JOUR.format(d)} à ${HEURE.format(d)}$fin$lieu")
        }
        p.travail?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Travail à rendre : $it" + (p.echeance?.let { e -> " pour le ${date(e)}" }.orEmpty())) }
        p.reponse?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Réponse de l'établissement : $it") }
    }

    /** Le serveur envoie un code : l'écran affiche les mots du site, et un code inconnu tel quel. */
    fun libelleQualite(code: String): String = when (code) {
        "eleve" -> "Élève"
        "representant_legal" -> "Représentant légal"
        "responsable_informe" -> "Responsable informé"
        "parent_information" -> "Parent informé"
        else -> code
    }

    fun detailProcedure(p: ProcedureFamille): String =
        listOf("Procédure ${p.numero}".trim(), p.etat, libelleQualite(p.qualite).takeIf { it.isNotBlank() }).filterNotNull().filter { it.isNotBlank() }.joinToString(" · ")

    fun complementsProcedure(p: ProcedureFamille): List<String> = buildList {
        p.faitsReproches?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Faits reprochés : $it") }
        p.finDelaiDefense?.let { add("Observations possibles jusqu'au ${date(it)}") }
        p.decisionPossibleLe?.let { add("Décision possible à partir du ${date(it)}") }
        p.sanction?.let { s ->
            val duree = s.dureeJours?.let { " ($it jour${if (it > 1) "s" else ""})" }.orEmpty()
            add("Sanction : ${s.libelle}$duree")
            if (s.debut != null) add("Du ${date(s.debut)}" + (s.fin?.let { " au ${date(it)}" }.orEmpty()))
            s.recoursJusquAu?.let { add("Recours possible jusqu'au ${date(it)}") }
        }
    }

    // ---- Observations de défense (DIS-165, DIS-175) ----

    const val NATURE_ECRITE = "ecrite"
    const val NATURE_RENDEZ_VOUS = "rendez_vous_demande"
    const val MAX_OBSERVATIONS = 8000
    const val MAX_RENDEZ_VOUS = 300

    /** Les deux gestes que le serveur accepte d'une famille ou d'un élève (code, libellé affiché). */
    val NATURES_DEPOT: List<Pair<String, String>> = listOf(
        NATURE_ECRITE to "Mes observations écrites",
        NATURE_RENDEZ_VOUS to "Je demande à être reçu(e)",
    )

    const val QUESTION_DEPOSER = "Envoyer ce message à l'établissement ? Il sera versé au dossier de la procédure, daté à l'envoi, et ne pourra être ni modifié ni retiré."
    const val MESSAGE_COUPURE_DEPOT = "La connexion a échoué : le message n'est peut-être pas déposé. Actualisez pour vérifier avant de recommencer."
    const val RAPPEL_DELAI = "L'établissement vérifie le délai au moment de l'envoi."

    fun libelleNatureDepot(code: String): String = NATURES_DEPOT.firstOrNull { it.first == code }?.second ?: lisible(code)

    fun maxDepot(nature: String): Int = if (nature == NATURE_RENDEZ_VOUS) MAX_RENDEZ_VOUS else MAX_OBSERVATIONS

    private fun longueur(t: String) = t.codePointCount(0, t.length)

    /** Longueur comptée comme le serveur : texte rogné, en caractères (pas en unités UTF-16). */
    fun longueurDepot(texte: String): Int = longueur(texte.trim())

    /** Message prêt à envoyer, ou `null` (geste inconnu, texte vide ou trop long). Le serveur juge ensuite. */
    fun depotObservations(nature: String, texte: String): DepotObservationsBody? {
        if (NATURES_DEPOT.none { it.first == nature }) return null
        val t = texte.trim()
        return if (t.isEmpty() || longueur(t) > maxDepot(nature)) null else DepotObservationsBody(nature, t)
    }

    /** Délai affiché avant d'écrire et dans la confirmation ; `null` si le serveur n'en donne pas. */
    fun delaiDefense(p: ProcedureFamille): String? =
        p.finDelaiDefense?.let { "Vous pouvez déposer vos observations jusqu'au ${date(it)}. $RAPPEL_DELAI" }

    fun infoDepot(o: ObservationDeposee): String {
        val quand = instant(o.creeLe)?.let { " le ${JOUR.format(it)} à ${HEURE.format(it)}" }.orEmpty()
        return "Votre message est déposé au dossier$quand."
    }

    fun ligneObservation(o: ObservationDeposee): String {
        val quand = instant(o.creeLe)?.let { "${JOUR.format(it)} à ${HEURE.format(it)}" } ?: o.creeLe
        val texte = o.texte?.trim()?.takeIf { it.isNotEmpty() }?.let { " : $it" }.orEmpty()
        return "Déposé le $quand · ${libelleNatureDepot(o.nature)}$texte"
    }

    fun intentionDeposer(procedureId: String, b: DepotObservationsBody) = "observations:$procedureId:${b.nature}:${b.texte.hashCode()}"

    fun ordonnerSuivis(l: List<SuiviFamille>) = l.sortedWith(compareByDescending<SuiviFamille> { it.enCours }.thenByDescending { it.ouvertLe })

    const val MAX_CONTESTATION = 2000
    const val CONTESTATION_EN_COURS = "Contestation en cours : l'établissement doit répondre par écrit."
    const val QUESTION_CONTESTER = "Envoyer cette contestation à la direction ? Elle sera enregistrée au dossier et ne pourra pas être modifiée."
    const val MESSAGE_COUPURE = "La connexion a échoué : la contestation n'est peut-être pas envoyée. Actualisez avant de recommencer."

    fun contestation(texte: String): ContesterBody? =
        texte.trim().takeIf { it.isNotEmpty() && it.length <= MAX_CONTESTATION }?.let { ContesterBody(it) }

    fun infoContestation(c: ContestationPunition) = "Contestation envoyée. Réponse attendue avant le ${date(c.echeance)}."

    fun intentionContester(punitionId: String, b: ContesterBody) = "contester:$punitionId:${b.texte.hashCode()}"

    fun detailSuivi(s: SuiviFamille): String =
        listOfNotNull(
            "Ouvert le ${instant(s.ouvertLe)?.let { JOUR.format(it) } ?: s.ouvertLe}",
            if (s.enCours) "En cours" else "Terminé",
            s.referentNom?.trim()?.takeIf { it.isNotEmpty() }?.let { "Référent : $it" },
        ).joinToString(" · ")

    fun ligneEntree(e: EntreeSuiviFamille): String {
        val signe = if (e.signeRepresentantLe != null) " (signée)" else ""
        return "${date(e.tenueLe)} · ${lisible(e.nature)}$signe" + e.texte.trim().takeIf { it.isNotEmpty() }?.let { " : $it" }.orEmpty()
    }
}

// ---------- Appels ----------

suspend fun ApiClient.punitionsFamille(eleveId: String): List<PunitionFamille> =
    get("/eleves/${ApiClient.seg(eleveId)}/discipline/punitions-famille", ListSerializer(PunitionFamille.serializer()))

suspend fun ApiClient.proceduresFamille(eleveId: String): List<ProcedureFamille> =
    get("/eleves/${ApiClient.seg(eleveId)}/discipline/procedures-famille", ListSerializer(ProcedureFamille.serializer()))

suspend fun ApiClient.suivisFamille(eleveId: String): List<SuiviFamille> =
    get("/discipline/famille/eleves/${ApiClient.seg(eleveId)}/suivis", ListSerializer(SuiviFamille.serializer()))

/** Dépose des observations (ou une demande de rendez-vous) : 201 avec la ligne versée ; le serveur refuse hors délai ou sans le droit. */
suspend fun ApiClient.deposerObservations(procedureId: String, corps: DepotObservationsBody, cle: String? = null): ObservationDeposee =
    post("/discipline/procedures/${ApiClient.seg(procedureId)}/observations", json.encodeToString(DepotObservationsBody.serializer(), corps), ObservationDeposee.serializer(), cle = cle)

suspend fun ApiClient.contesterPunition(punitionId: String, corps: ContesterBody, cle: String? = null): ContestationPunition =
    post("/discipline/punitions/${ApiClient.seg(punitionId)}/contester", json.encodeToString(ContesterBody.serializer(), corps), ContestationPunition.serializer(), cle = cle)

// ---------- Module (registre) ----------

/** Vie scolaire de l'enfant (socle 20) : punitions, procédures, suivis ; lecture, pour la famille. */
val MODULE_DISCIPLINE_FAMILLE = Module("DISCIPLINE_FAMILLE", "Vie scolaire de l'enfant", 204, "valide")

val DECLARATION_DISCIPLINE_FAMILLE = declarer(MODULE_DISCIPLINE_FAMILLE) { it.profil == Profil.FAMILLE }

// ---------- Élève ----------

/**
 * Ma discipline (élève) : le serveur ne sert au compte élève que les **procédures** dont il est destinataire
 * (`procedures-famille`). Punitions, retenues et faits lui sont refusés (réservés aux représentants légaux).
 */
object MaDiscipline {
    const val PERIMETRE = "Vous voyez ici les procédures disciplinaires qui vous sont adressées, et vous pouvez y déposer vos observations. Si votre établissement l'a autorisé, vous voyez aussi vos propres punitions et retenues. Les faits signalés restent réservés aux représentants légaux."
    const val PUNITIONS_VIDE = "Aucune punition ni retenue."
    const val VIDE = "Aucune procédure disciplinaire ne vous est adressée."
}

/** Élève : ses punitions et retenues quand l'établissement l'a autorisé (réglage) ; `null` si le serveur refuse (réglage éteint). */
suspend fun ApiClient.mesPunitions(eleveId: String): List<PunitionFamille>? =
    try {
        punitionsFamille(eleveId)
    } catch (e: ErreurApi.Interdit) {
        null
    }

val MODULE_MA_DISCIPLINE = Module("MA_DISCIPLINE", "Ma discipline", 128, "valide")

val DECLARATION_MA_DISCIPLINE = declarer(MODULE_MA_DISCIPLINE) { it.profil == Profil.ELEVE }
