package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Conseils de classe : préparation, décisions, avis sur les vœux (socle 21, lots EVA-08 / EVA-09 / ORI-02) ----------
// Sources : `ent-types/src/evaluations.rs` (`ConseilDto`, `PreparationConseilDto`, `PreparationEleveDto`, `DecisionConseilDto`,
// `DecisionConseilBody`, `VoeuAvisDto`, `AvisVoeuBody`), `ent-db/src/evaluations_conseil.rs` et `ent-api/src/evaluations.rs`.
// Personnel qui a le droit `conseils.gerer`. Le serveur décide de tout : qui voit quels élèves (D-022), qui peut décider
// (direction ou professeur principal : `peut_decider`), absences, retards et sanctions « non communiqués » pour qui ne les suit
// pas. Mentions et décisions sont des **décisions humaines** (H) : l'appli ne propose rien et ne remplit rien à la place du
// conseil ; chaque enregistrement est un geste explicite. La planification et l'arrêt des périodes restent sur le web. Rien
// n'est gardé hors ligne (préfixe `/evaluations/conseils`).

@Serializable
data class ConseilClasseVue(
    val id: String,
    val classe: String = "",
    @SerialName("classe_id") val classeId: String? = null,
    @SerialName("periode_libelle") val periodeLibelle: String = "",
    /** Date `AAAA-MM-JJ`. */
    val jour: String,
    /** Heure `HH:MM:SS`. */
    val heure: String = "",
    val lieu: String = "",
    val statut: String = "",
)

@Serializable
data class DecisionConseilVue(
    val appreciation: String = "",
    val mention: String? = null,
    @SerialName("decision_code") val decisionCode: String? = null,
    @SerialName("avis_orientation") val avisOrientation: String? = null,
    @SerialName("decided_at") val decidedAt: String? = null,
)

@Serializable
data class VoeuAvisVue(
    @SerialName("voeu_id") val voeuId: String,
    @SerialName("avis_id") val avisId: String? = null,
    val rang: Int = 0,
    @SerialName("filiere_libelle") val filiereLibelle: String = "",
    /** `favorable`, `reserve`, `defavorable`, ou rien tant que le conseil n'a pas donné son avis. */
    val avis: String? = null,
    val motivation: String = "",
    @SerialName("reponse_famille") val reponseFamille: String? = null,
)

@Serializable
data class EleveConseil(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String = "",
    @SerialName("moyenne_generale") val moyenneGenerale: Double? = null,
    /** Matières avec moyenne mais sans appréciation du professeur. */
    @SerialName("appreciations_manquantes") val appreciationsManquantes: List<String> = emptyList(),
    @SerialName("appreciation_generale") val appreciationGenerale: String? = null,
    /** `null` : non communiqué (l'acteur ne suit pas l'élève en vie scolaire). */
    val absences: Long? = null,
    @SerialName("absences_non_justifiees") val absencesNonJustifiees: Long? = null,
    val retards: Long? = null,
    /** `null` : non communiqué (sans `suivi.eleve` sur l'élève). */
    val sanctions: Long? = null,
    val decision: DecisionConseilVue? = null,
    val voeux: List<VoeuAvisVue> = emptyList(),
)

/** `GET /evaluations/conseils/{id}/preparation`. */
@Serializable
data class PreparationConseil(
    val conseil: ConseilClasseVue,
    @SerialName("moyenne_classe") val moyenneClasse: Double? = null,
    @SerialName("appreciations_manquantes") val appreciationsManquantes: Int = 0,
    @SerialName("appreciations_generales_manquantes") val appreciationsGeneralesManquantes: Int = 0,
    /** L'acteur peut saisir les décisions (direction ou professeur principal). */
    @SerialName("peut_decider") val peutDecider: Boolean = false,
    val eleves: List<EleveConseil> = emptyList(),
)

@Serializable
data class DecisionConseilCorps(
    @SerialName("eleve_id") val eleveId: String,
    val appreciation: String,
    val mention: String? = null,
    @SerialName("decision_code") val decisionCode: String? = null,
    @SerialName("avis_orientation") val avisOrientation: String? = null,
)

@Serializable
data class AvisVoeuCorps(
    @SerialName("voeu_id") val voeuId: String,
    val avis: String,
    val motivation: String,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ConseilClasse {
    const val PREFIXE_CHEMINS = "/evaluations/conseils"
    const val APPRECIATION_MAX = 2000
    const val AVIS_ORIENTATION_MAX = 1000
    const val MOTIVATION_MAX = 1000

    val MODULE = Module("CONSEILS_CLASSE", "Conseils de classe", 262, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("conseils.gerer") }

    /** Mentions connues du serveur, avec leur libellé. « aucune » n'est pas proposée : ne rien choisir revient au même. */
    val MENTIONS: List<Pair<String, String>> = listOf(
        "felicitations" to "Félicitations",
        "complement" to "Compliments",
        "encouragements" to "Encouragements",
        "mise_en_garde_travail" to "Mise en garde (travail)",
        "mise_en_garde_conduite" to "Mise en garde (conduite)",
    )

    val DECISIONS: List<Pair<String, String>> = listOf(
        "passage" to "Passage en classe supérieure",
        "redoublement" to "Redoublement",
        "orientation" to "Orientation",
        "reserve" to "Décision réservée",
    )

    val AVIS: List<Pair<String, String>> = listOf("favorable" to "Favorable", "reserve" to "Réservé", "defavorable" to "Défavorable")

    fun libelleMention(code: String?): String? = code?.let { c -> MENTIONS.firstOrNull { it.first == c }?.second ?: if (c == "aucune") null else c }

    fun libelleDecision(code: String?): String? = code?.let { c -> DECISIONS.firstOrNull { it.first == c }?.second ?: if (c == "aucune") null else c }

    fun libelleAvis(code: String?): String? = code?.let { c -> AVIS.firstOrNull { it.first == c }?.second ?: c }

    fun libelleStatut(s: String): String = when (s) {
        "planifie" -> "Planifié"
        "tenu" -> "Tenu"
        "annule" -> "Annulé"
        else -> s
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun heure(h: String): String = if (h.length >= 5) h.substring(0, 5).replace(':', 'h') else h

    fun libelleConseil(c: ConseilClasseVue): String = "${c.classe} · ${c.periodeLibelle}".trim(' ', '·')

    fun detailConseil(c: ConseilClasseVue): String =
        listOfNotNull("${jour(c.jour)} à ${heure(c.heure)}".trim(), c.lieu.ifBlank { null }).joinToString(" · ")

    /** Les conseils à venir ou du jour d'abord (par date croissante), puis les passés (du plus récent au plus ancien). */
    fun conseilsTries(l: List<ConseilClasseVue>, aujourdhui: String): List<ConseilClasseVue> {
        val (avenir, passes) = l.partition { it.jour >= aujourdhui }
        return avenir.sortedWith(compareBy({ it.jour }, { it.heure })) + passes.sortedWith(compareByDescending<ConseilClasseVue> { it.jour }.thenByDescending { it.heure })
    }

    /** Nombre écrit à la française, deux décimales (« 12,50 »), sans dépendre de la langue de l'appareil. */
    fun nombre(v: Double): String = String.format(java.util.Locale.ROOT, "%.2f", v).replace('.', ',')

    fun libelleMoyenne(v: Double?): String = if (v == null) "Pas de moyenne" else "${nombre(v)} / 20"

    fun nomEleve(e: EleveConseil): String = listOf(e.nom, e.prenom).filter { it.isNotBlank() }.joinToString(" ")

    fun libelleVieScolaire(e: EleveConseil): String? {
        val morceaux = mutableListOf<String>()
        e.absences?.let {
            val nj = e.absencesNonJustifiees?.let { n -> ", dont $n non justifiée${if (n > 1) "s" else ""}" } ?: ""
            morceaux += "$it absence${if (it > 1) "s" else ""}$nj"
        }
        e.retards?.let { morceaux += "$it retard${if (it > 1) "s" else ""}" }
        e.sanctions?.let { morceaux += "$it sanction${if (it > 1) "s" else ""}" }
        return morceaux.takeIf { it.isNotEmpty() }?.joinToString(" · ")
    }

    fun aDecision(e: EleveConseil): Boolean = e.decision != null

    /** Affichage seulement : le serveur refuse un conseil annulé, et toute retouche d'une décision d'un conseil tenu. */
    fun peutSaisirDecision(c: ConseilClasseVue, peutDecider: Boolean, e: EleveConseil): Boolean =
        peutDonnerAvis(c, peutDecider) && !(c.statut == "tenu" && e.decision?.decidedAt != null)

    fun peutDonnerAvis(c: ConseilClasseVue, peutDecider: Boolean): Boolean = peutDecider && c.statut != "annule"

    /** « 12 décisions sur 28 ». */
    fun progression(p: PreparationConseil): String {
        val n = p.eleves.count { aDecision(it) }
        return "$n décision${if (n > 1) "s" else ""} sur ${p.eleves.size}"
    }

    /** Alertes du serveur à montrer en tête : appréciations manquantes (EVA-06). */
    fun alertes(p: PreparationConseil): List<String> = buildList {
        if (p.appreciationsManquantes > 0) add("${p.appreciationsManquantes} appréciation${if (p.appreciationsManquantes > 1) "s" else ""} de matière manquante${if (p.appreciationsManquantes > 1) "s" else ""}")
        if (p.appreciationsGeneralesManquantes > 0) add("${p.appreciationsGeneralesManquantes} appréciation${if (p.appreciationsGeneralesManquantes > 1) "s" else ""} générale${if (p.appreciationsGeneralesManquantes > 1) "s" else ""} manquante${if (p.appreciationsGeneralesManquantes > 1) "s" else ""}")
    }

    /** Résumé de la décision déjà prise, ou `null` s'il n'y en a pas. */
    fun libelleDecisionPrise(d: DecisionConseilVue?): String? {
        if (d == null) return null
        return listOfNotNull(libelleDecision(d.decisionCode), libelleMention(d.mention)).joinToString(" · ").ifBlank { "Appréciation enregistrée" }
    }

    /**
     * Corps d'une décision. `null` si la saisie dépasse les limites du serveur : le bouton reste inactif. Mention et décision
     * ne sont jamais préremplies : sans choix explicite, rien n'est envoyé (`null`). Une appréciation vide est permise (le
     * serveur l'accepte) : le conseil peut ne noter que la mention ou la décision.
     */
    fun corpsDecision(eleveId: String, appreciation: String, mention: String?, decision: String?, avisOrientation: String): DecisionConseilCorps? {
        val a = appreciation.trim()
        val o = avisOrientation.trim()
        if (a.length > APPRECIATION_MAX || o.length > AVIS_ORIENTATION_MAX) return null
        if (a.any { it.isISOControl() && it != '\n' } || o.any { it.isISOControl() && it != '\n' }) return null
        if (mention != null && MENTIONS.none { it.first == mention }) return null
        if (decision != null && DECISIONS.none { it.first == decision }) return null
        if (a.isEmpty() && mention == null && decision == null && o.isEmpty()) return null
        return DecisionConseilCorps(eleveId, a, mention, decision, o.ifEmpty { null })
    }

    /** Corps d'un avis sur un vœu. `null` sans avis choisi ou si la motivation dépasse la limite. */
    fun corpsAvisVoeu(voeuId: String, avis: String?, motivation: String): AvisVoeuCorps? {
        val m = motivation.trim()
        if (avis == null || AVIS.none { it.first == avis } || m.length > MOTIVATION_MAX) return null
        if (m.any { it.isISOControl() && it != '\n' }) return null
        return AvisVoeuCorps(voeuId, avis, m)
    }

    fun intentionDecision(conseilId: String, eleveId: String): String = "conseil-decision:$conseilId:$eleveId"

    fun intentionAvis(conseilId: String, voeuId: String): String = "conseil-avis:$conseilId:$voeuId"
}

// ---------- Appels ----------

suspend fun ApiClient.conseilsClasse(): List<ConseilClasseVue> =
    get("/evaluations/conseils", ListSerializer(ConseilClasseVue.serializer()))

suspend fun ApiClient.preparationConseil(id: String): PreparationConseil =
    get("/evaluations/conseils/${ApiClient.seg(id)}/preparation", PreparationConseil.serializer())

suspend fun ApiClient.deciderConseil(id: String, corps: DecisionConseilCorps, cle: String? = null): DecisionConseilVue =
    put("/evaluations/conseils/${ApiClient.seg(id)}/decisions", json.encodeToString(DecisionConseilCorps.serializer(), corps), DecisionConseilVue.serializer(), cle = cle)

suspend fun ApiClient.avisVoeuConseil(id: String, corps: AvisVoeuCorps, cle: String? = null): VoeuAvisVue =
    put("/evaluations/conseils/${ApiClient.seg(id)}/avis-voeux", json.encodeToString(AvisVoeuCorps.serializer(), corps), VoeuAvisVue.serializer(), cle = cle)
