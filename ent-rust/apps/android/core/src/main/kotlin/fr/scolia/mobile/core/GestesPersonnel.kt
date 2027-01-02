package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate

// ---------- Petits gestes du personnel, jusqu'ici réservés au web ----------
// Sorties anticipées du jour, heures de périscolaire, remarques sur les repas, faits notés à l'accueil (fiche élève) et
// « informer la famille » d'un passage à l'infirmerie. Le serveur juge chaque appel ; on ne décode que ce qui s'affiche.

/** `GET /vs/sorties/anticipees` : les journées écourtées du jour. */
@Serializable
data class SortieAnticipee(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_label") val eleve: String,
    @SerialName("fin_prevue") val finPrevue: String,
    @SerialName("fin_maintenue") val finMaintenue: String,
    @SerialName("peut_sortir_a") val peutSortirA: String? = null,
    val motif: String = "",
)

/** `GET /periscolaire/heures` : les heures tenues par intervenant. */
@Serializable
data class HeuresIntervenant(
    @SerialName("agent_id") val agentId: String,
    val nom: String,
    val seances: Long = 0,
    val minutes: Long = 0,
)

@Serializable
data class RemarqueRepas(val id: String, val jour: String, val nature: String, val texte: String, val suite: String? = null)

@Serializable
data class RemarqueRepasBody(val nature: String, val texte: String)

@Serializable
data class SuiteRemarqueBody(val suite: String)

/** Un fait de la main courante qui désigne l'élève. */
@Serializable
data class FaitAccueil(val id: String, @SerialName("survenu_le") val survenuLe: String, val texte: String? = null)

/** Un passage du jour à l'infirmerie : ni motif ni soin (l'appli ne les décode pas). */
@Serializable
data class PassageJour(
    val id: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    @SerialName("heure_arrivee") val heureArrivee: String? = null,
    @SerialName("visible_famille") val visibleFamille: Boolean = false,
    @SerialName("famille_information") val familleInformation: String = "",
)

/** Ce que le serveur dit de l'avis qu'on vient de demander : les personnes avisées, ou personne. */
@Serializable
data class AvisFamille(
    val avises: List<String> = emptyList(),
    @SerialName("personne_a_aviser") val personneAAviser: Boolean = false,
)

object GestesPersonnel {
    val MODULE_SORTIES = Module("SORTIES_ANTICIPEES", "Sorties anticipées", 71, "liste")
    val MODULE_HEURES = Module("HEURES_PERISCOLAIRE", "Heures de périscolaire", 72, "liste")
    val MODULE_REMARQUES = Module("REMARQUES_REPAS", "Remarques sur les repas", 73, "liste")

    val DECLARATION_SORTIES: DeclarationModule = declarer(MODULE_SORTIES) { c ->
        c.profil == Profil.PERSONNEL && (c.aEtablissement("sorties.gerer") || c.aEtablissement("sorties.controler"))
    }
    val DECLARATION_HEURES: DeclarationModule = declarer(MODULE_HEURES) { c ->
        c.profil == Profil.PERSONNEL && c.aEtablissement("periscolaire.gerer")
    }
    val DECLARATION_REMARQUES: DeclarationModule = declarer(MODULE_REMARQUES) { c ->
        c.profil == Profil.PERSONNEL && c.aEtablissement("repas.gerer")
    }

    fun heure(h: String?): String = h?.take(5) ?: ""

    fun detailSortie(s: SortieAnticipee): String =
        "Fin prévue à ${heure(s.finPrevue)}, ramenée à ${heure(s.finMaintenue)}" + (s.peutSortirA?.let { ". Peut sortir à ${heure(it)}" } ?: "")

    /** Début de l'année scolaire en cours : le 1er septembre, comme sur le web. */
    fun debutAnnee(jour: LocalDate): LocalDate = LocalDate.of(if (jour.monthValue >= 9) jour.year else jour.year - 1, 9, 1)

    fun detailHeures(h: HeuresIntervenant): String =
        "${h.minutes / 60} h ${"%02d".format(h.minutes % 60)} (${h.seances} séance(s))"

    fun libelleNature(n: String): String = if (n == "plainte") "Plainte" else "Proposition"

    /** De 3 à 500 caractères, comme le serveur l'exige. */
    fun remarque(nature: String, texte: String): RemarqueRepasBody? =
        texte.trim().takeIf { it.length in 3..500 }?.let { RemarqueRepasBody(nature, it) }

    fun libelleInformation(p: PassageJour): String = if (p.familleInformation == "informee") "Famille informée" else "Famille non informée"

    /** Jamais deux fois. Qui peut recevoir l'avis, c'est le serveur qui le décide (`visible_famille` n'y est pour rien). */
    fun peutInformer(p: PassageJour): Boolean = p.familleInformation != "informee"

    /** La même phrase que sur le web : qui a été avisé, ou qu'il faut prévenir de vive voix. */
    fun compteRenduAvis(a: AvisFamille): String = when {
        a.avises.isNotEmpty() -> "Avisé(s), sans détail médical : ${a.avises.joinToString(", ")}."
        a.personneAAviser -> "Personne n'a pu être avisé (ni responsable habilité, ni compte de l'élève) : prévenez de vive voix."
        else -> "L'avis avait déjà été envoyé."
    }

    fun intentionRemarque(b: RemarqueRepasBody): String = "remarque-repas:${b.nature}:${b.texte}"

    fun intentionSuite(id: String, suite: String): String = "remarque-repas-suite:$id:$suite"

    fun intentionInformer(id: String): String = "informer-famille:$id"
}

suspend fun ApiClient.sortiesAnticipees(): List<SortieAnticipee> = get("/vs/sorties/anticipees", ListSerializer(SortieAnticipee.serializer()))

suspend fun ApiClient.heuresPeriscolaire(du: String, au: String): List<HeuresIntervenant> =
    get("/periscolaire/heures?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(HeuresIntervenant.serializer()))

suspend fun ApiClient.remarquesRepas(du: String, au: String): List<RemarqueRepas> =
    get("/repas/remarques?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(RemarqueRepas.serializer()))

suspend fun ApiClient.noterRemarqueRepas(b: RemarqueRepasBody, cle: String? = null) {
    postSansReponse("/repas/remarques", json.encodeToString(RemarqueRepasBody.serializer(), b), cle)
}

suspend fun ApiClient.noterSuiteRemarque(id: String, suite: String, cle: String? = null) {
    postSansReponse("/repas/remarques/${ApiClient.seg(id)}/suite", json.encodeToString(SuiteRemarqueBody.serializer(), SuiteRemarqueBody(suite.trim())), cle)
}

suspend fun ApiClient.faitsAccueil(eleveId: String): List<FaitAccueil> =
    get("/eleves/${ApiClient.seg(eleveId)}/faits-accueil", ListSerializer(FaitAccueil.serializer()))

suspend fun ApiClient.passagesDuJour(jour: String): List<PassageJour> =
    get("/sante/passages?jour=${ApiClient.q(jour)}", ListSerializer(PassageJour.serializer()))

suspend fun ApiClient.informerFamillePassage(id: String, cle: String? = null): AvisFamille =
    postSansCorps("/sante/passages/${ApiClient.seg(id)}/informer-famille", AvisFamille.serializer(), cle)
