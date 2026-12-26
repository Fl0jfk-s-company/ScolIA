package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Appréciations de bulletin par cours (socle 21, lot V6 ; EVA-195, EVA-200) ----------
// Sources : `ent-api/src/evaluations_v6.rs` (`GET /eva/v6/cours/{id}/serie?periode_id=`, `POST /eva/v6/appreciations`),
// `ent-types/src/evaluations_v6.rs` (`SerieCoursDto`, `LigneSerieDto`, `AppreciationV6Dto`, `SaisirAppreciationBody`, `ControleDto`).
// Le professeur choisit un de ses cours et une période, voit chaque élève avec sa moyenne du cours à côté et écrit l'appréciation :
// brouillon (lui seul) ou validée (imprimée au bulletin). Le serveur juge le droit sur le cours, la fenêtre de la période, la
// longueur, les mots interdits et les conflits de version ; il renvoie des avertissements de cohérence (non bloquants) que l'appli
// affiche tels quels. Les appréciations générales, la banque de phrases, l'aide de l'IA, l'historique et les remarques restent sur le
// web. Jamais en cache hors ligne : le texte à l'écran est celui de l'instant.

@Serializable
data class AppreciationBulletin(
    val id: String,
    @SerialName("periode_id") val periodeId: String = "",
    @SerialName("eleve_id") val eleveId: String = "",
    @SerialName("type") val typeAppreciation: String = "cours",
    @SerialName("cours_id") val coursId: String? = null,
    val texte: String = "",
    /** `brouillon` ou `validee`. */
    val etat: String,
    val version: Int,
    @SerialName("aide_ia") val aideIa: Boolean = false,
    @SerialName("de_moi") val deMoi: Boolean = false,
    @SerialName("maj_le") val majLe: String = "",
    val longueur: Int = 0,
    val limite: Int = 0,
)

@Serializable
data class ControleAppreciation(val code: String = "", val message: String)

@Serializable
data class LigneSerieAppreciation(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    @SerialName("moyenne_m") val moyenneM: Long? = null,
    @SerialName("nb_comptees") val nbComptees: Int = 0,
    @SerialName("etat_periode") val etatPeriode: String? = null,
    @SerialName("saisie_ouverte") val saisieOuverte: Boolean = false,
    val appreciation: AppreciationBulletin? = null,
    @SerialName("brouillon_d_un_autre") val brouillonDUnAutre: Boolean = false,
    val controles: List<ControleAppreciation> = emptyList(),
)

@Serializable
data class SerieAppreciations(
    @SerialName("cours_id") val coursId: String,
    @SerialName("periode_id") val periodeId: String,
    val libelle: String,
    @SerialName("peut_saisir") val peutSaisir: Boolean = false,
    val limite: Int = 0,
    val eleves: List<LigneSerieAppreciation> = emptyList(),
)

/** Pas de valeur par défaut : toutes les clés partent, `type` et `valider` compris (le serveur les exige). */
@Serializable
data class SaisieAppreciationCorps(
    @SerialName("periode_id") val periodeId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("type") val typeAppreciation: String,
    @SerialName("cours_id") val coursId: String,
    val texte: String,
    val valider: Boolean,
    @SerialName("version_attendue") val versionAttendue: Int?,
)

@Serializable
data class AppreciationEnregistree(
    val appreciation: AppreciationBulletin,
    val controles: List<ControleAppreciation> = emptyList(),
)

object Appreciations {
    val MODULE = Module("APPRECIATIONS", "Appréciations de bulletin", 281, "modifier")

    /** Le professeur qui enseigne ; le serveur juge le droit sur chaque cours. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.enseigne }

    const val FAMILLE_INTENTION = "appreciation:"
    const val TEXTE_REQUIS = "Écrivez l'appréciation."
    const val CONFLIT = "Cette appréciation a changé entre-temps. Fermez la fenêtre, relisez le texte à jour et recommencez."
    const val REFUS = "Vous ne pouvez pas écrire cette appréciation (période fermée ou cours qui n'est pas le vôtre)."
    const val RESTE_WEB = "Appréciation générale, banque de phrases, aide à la rédaction et historique : sur le web."
    const val TYPE_COURS = "cours"

    fun libelleEtat(l: LigneSerieAppreciation): String = when {
        l.appreciation == null && l.brouillonDUnAutre -> "Brouillon d'un collègue"
        l.appreciation == null -> "Sans appréciation"
        l.appreciation.etat == "validee" -> "Validée"
        l.appreciation.etat == "brouillon" -> "Brouillon"
        else -> l.appreciation.etat
    }

    fun nomComplet(l: LigneSerieAppreciation) = "${l.prenom} ${l.nom}".trim()

    /** « 12,50 » ou « — » : même règle que le suivi des évaluations. */
    fun moyenne(l: LigneSerieAppreciation) = SuiviEvaluations.moyenne(l.moyenneM)

    fun resume(s: SerieAppreciations): String {
        val total = s.eleves.size
        if (total == 0) return "Aucun élève dans ce cours sur la période."
        val faites = s.eleves.count { it.appreciation?.etat == "validee" }
        return "$faites appréciation${if (faites > 1) "s" else ""} validée${if (faites > 1) "s" else ""} sur $total."
    }

    /** L'élève peut recevoir une appréciation maintenant (droit sur le cours et fenêtre de la période ouverte). */
    fun peutEcrire(s: SerieAppreciations, l: LigneSerieAppreciation) = s.peutSaisir && l.saisieOuverte

    fun limite(s: SerieAppreciations, l: LigneSerieAppreciation): Int = l.appreciation?.limite?.takeIf { it > 0 } ?: s.limite

    fun texteInitial(l: LigneSerieAppreciation) = l.appreciation?.texte.orEmpty()

    /** Erreur de saisie à afficher avant l'envoi, ou `null` ; le serveur contrôle aussi (longueur, mots interdits). */
    fun erreur(texte: String, limite: Int): String? {
        val t = nettoyer(texte)
        return when {
            t.isEmpty() -> TEXTE_REQUIS
            limite > 0 && t.length > limite -> "Au plus $limite caractères (${t.length} saisis)."
            else -> null
        }
    }

    fun nettoyer(texte: String) = texte.replace("\r\n", "\n").trim()

    fun corps(s: SerieAppreciations, l: LigneSerieAppreciation, texte: String, valider: Boolean) = SaisieAppreciationCorps(
        periodeId = s.periodeId,
        eleveId = l.eleveId,
        typeAppreciation = TYPE_COURS,
        coursId = s.coursId,
        texte = nettoyer(texte),
        valider = valider,
        versionAttendue = l.appreciation?.version,
    )

    /** Même saisie (cours, période, élève, texte, validation) : même clé, donc un renvoi n'écrit pas deux versions. */
    fun intention(c: SaisieAppreciationCorps) =
        "appreciation:${c.coursId}:${c.periodeId}:${c.eleveId}:${c.valider}:${c.versionAttendue ?: 0}\u001F${c.texte}"

    fun libelleEnregistree(r: AppreciationEnregistree) =
        if (r.appreciation.etat == "validee") "Appréciation validée." else "Brouillon enregistré."
}

suspend fun ApiClient.serieAppreciations(coursId: String, periodeId: String): SerieAppreciations =
    get("/eva/v6/cours/${ApiClient.seg(coursId)}/serie?periode_id=${ApiClient.q(periodeId)}", SerieAppreciations.serializer())

suspend fun ApiClient.saisirAppreciation(corps: SaisieAppreciationCorps, cle: String? = null): AppreciationEnregistree =
    post("/eva/v6/appreciations", json.encodeToString(SaisieAppreciationCorps.serializer(), corps), AppreciationEnregistree.serializer(), cle = cle)
