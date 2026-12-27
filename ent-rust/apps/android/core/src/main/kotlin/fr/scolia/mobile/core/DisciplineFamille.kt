package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Vie scolaire de l'enfant, côté famille (socle 20 : discipline D2, D3, D8) ----------
// Sources : `ent-db/src/discipline_d2.rs` (`PunitionFamille`), `discipline_d3.rs` (`ProcedureFamille`, `SanctionFamille`),
// `discipline_d8.rs` (`SuiviFamille`). Seule écriture : **contester une punition** (après confirmation) ; déposer des observations de défense,
// signer une entrée de suivi et ouvrir une pièce engagent la famille et se font sur le web (D-003). Le serveur ne rend que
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
    val sanction: SanctionDisciplinaire? = null,
)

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

    const val MENTION_WEB = "Déposer des observations, signer une entrée de suivi et ouvrir les pièces se font sur le web."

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

    fun detailProcedure(p: ProcedureFamille): String =
        listOf("Procédure ${p.numero}".trim(), p.etat, p.qualite.takeIf { it.isNotBlank() }).filterNotNull().filter { it.isNotBlank() }.joinToString(" · ")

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
    const val PERIMETRE = "Vous voyez ici les procédures disciplinaires qui vous sont adressées. Les punitions, retenues et faits signalés ne sont pas encore consultables depuis le compte élève."
    const val VIDE = "Aucune procédure disciplinaire ne vous est adressée."
}

val MODULE_MA_DISCIPLINE = Module("MA_DISCIPLINE", "Ma discipline", 128, "valide")

val DECLARATION_MA_DISCIPLINE = declarer(MODULE_MA_DISCIPLINE) { it.profil == Profil.ELEVE }
