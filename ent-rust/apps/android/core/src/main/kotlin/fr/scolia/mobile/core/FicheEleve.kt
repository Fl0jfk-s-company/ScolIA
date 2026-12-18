package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Fiche élève allégée (socle 2, lot E10) ----------
// Sources : `ent-types/src/eleve_synthese.rs` (`EleveLigneDto`, `EleveListeDto`, `EleveFicheDto`, `SyntheseDto`) et les
// routes `GET /eleves/liste`, `GET /eleves/{id}`, `GET /eleves/{id}/synthese` (déjà versées, aucune route ajoutée).
// Conception (`docs/socles/02_ELEVE.md` §14, « Mobile ») : photo, nom, classe, pastilles autorisées ; **jamais l'état civil
// complet ni les identifiants**. Minimisation côté appli : `EleveAllege` n'a PAS de champ pour l'INE, le sexe, la date de
// naissance, le badge ni la sortie ; même si le serveur les rendait à ce lecteur, l'appli ne les décode pas. Le serveur
// reste juge (portée, élèves protégés = 404, pastilles filtrées par droits). Jamais de cache hors ligne.

@Serializable
data class EleveLigne(
    val id: String,
    val prenom: String,
    val nom: String,
    val classe: String? = null,
    val statut: String = "actif",
)

@Serializable
data class EleveListe(
    val eleves: List<EleveLigne> = emptyList(),
    val total: Long = 0,
    val decalage: Long = 0,
    val limite: Long = 0,
    val tronque: Boolean = false,
    /** `etablissement` ou `perimetre` (par exemple les classes d'un professeur). */
    val portee: String = "perimetre",
    val classes: List<String> = emptyList(),
)

/** `GET /eleves/{id}` réduit à l'allégé : désignation, classe, régime, site. Rien d'autre n'est décodé. */
@Serializable
data class EleveAllege(
    val id: String,
    val nom: String,
    val prenom: String,
    val status: String = "actif",
    val classe: String? = null,
    val regime: String? = null,
    val site: String? = null,
)

@Serializable
data class Pastille(
    val code: String,
    val domaine: String = "",
    val libelle: String,
    val gravite: String = "information",
    @SerialName("valeur_code") val valeurCode: String? = null,
    @SerialName("valeur_date") val valeurDate: String? = null,
    val du: String? = null,
)

/** `GET /eleves/{id}/synthese` : seules les pastilles sont reprises (les tuiles renvoient vers des écrans du web). */
@Serializable
data class SyntheseEleve(
    @SerialName("eleve_id") val eleveId: String,
    val pastilles: List<Pastille> = emptyList(),
)

object FicheEleve {
    const val PAGE = 30

    /** Au moins deux caractères pour chercher un nom ; vide = les premiers élèves de ma portée. */
    fun termeRecevable(q: String): Boolean = q.trim().let { it.isEmpty() || it.codePointCount(0, it.length) >= 2 }

    fun libelleStatut(statut: String): String = when (statut) {
        "actif" -> "Inscrit"
        "preinscrit" -> "Préinscrit"
        "sorti" -> "Sorti"
        else -> statut
    }

    fun libelleGravite(g: String): String = when (g) {
        "alerte" -> "Alerte"
        "attention" -> "Attention"
        "information" -> "Information"
        else -> g
    }

    /** Alerte d'abord (le serveur les rend déjà ainsi ; l'ordre est reposé ici pour ne pas en dépendre). */
    fun ordonnees(l: List<Pastille>): List<Pastille> {
        val rang = listOf("alerte", "attention", "information")
        return l.sortedBy { p -> rang.indexOf(p.gravite).let { if (it < 0) rang.size else it } }
    }

    /** « jusqu'au 12/01/2027 » quand la pastille porte une échéance. */
    fun echeance(p: Pastille, dateFr: (String) -> String): String? = p.valeurDate?.let { "jusqu'au ${dateFr(it)}" }

    fun nomComplet(l: EleveLigne) = "${l.prenom} ${l.nom}"

    /** Résumé « 31 élèves » ou « 30 sur 120 : précisez la recherche ». */
    fun resume(l: EleveListe): String = when {
        l.eleves.isEmpty() -> "Aucun élève."
        l.tronque || l.total > l.eleves.size + l.decalage -> "${l.eleves.size + l.decalage} sur ${l.total} : précisez la recherche ou chargez la suite."
        else -> if (l.total == 1L) "1 élève" else "${l.total} élèves"
    }

    fun encore(l: EleveListe): Boolean = l.decalage + l.eleves.size < l.total
}

// ---------- Appels ----------

suspend fun ApiClient.listerEleves(q: String, decalage: Long = 0, limite: Int = FicheEleve.PAGE): EleveListe =
    get("/eleves/liste?q=${ApiClient.q(q.trim())}&limite=$limite&decalage=$decalage", EleveListe.serializer())

suspend fun ApiClient.ficheEleve(id: String): EleveAllege =
    get("/eleves/${ApiClient.seg(id)}", EleveAllege.serializer())

suspend fun ApiClient.syntheseEleve(id: String): SyntheseEleve =
    get("/eleves/${ApiClient.seg(id)}/synthese", SyntheseEleve.serializer())
