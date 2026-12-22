package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Internat : vœux de cohabitation » (socle 41, palier I8, côté famille) : la famille d'un interne choisit
// jusqu'à trois camarades de classe avec qui partager une chambre. C'est un souhait : l'internat décide de la répartition.
// Sources : `ent-types/src/internat_rentree.rs` (`VoeuxAnneeFamilleDto`, `VoeuxFamilleDto`, `CamaradeVoeuDto`, `VoeuxSaisieDto`) ;
// routes `GET /internat/rentree/voeux/famille/annees` (l'identifiant de l'année de répartition, que l'API famille ne portait
// pas), `GET /internat/rentree/voeux/famille?annee_id=&eleve_id=` et `PUT /internat/rentree/voeux/famille`.
// Le serveur juge tout : lien parent-enfant, camarades de la même classe et internes, élèves protégés exclus, trois vœux au plus,
// pas de doublon. Il ne rend que prénom et nom des camarades. L'appli ne calcule aucune règle : elle propose, le serveur refuse.
// Les séparations demandées, la répartition et l'acceptation de chambre restent sur le web. Rien en cache hors ligne.

/** Une année de répartition ouverte aux vœux pour un enfant interne. */
@Serializable
data class VoeuxAnneeFamille(
    @SerialName("annee_id") val anneeId: String,
    val libelle: String,
    /** Jour de rentrée (date ISO). */
    val rentree: String,
    @SerialName("eleve_id") val eleveId: String,
    val prenom: String,
)

@Serializable
data class CamaradeVoeu(
    @SerialName("eleve_id") val eleveId: String,
    val prenom: String,
    val nom: String,
)

/** Ce que voit la famille : les camarades possibles et les choix actuels, du préféré au moins souhaité. */
@Serializable
data class VoeuxFamille(
    val camarades: List<CamaradeVoeu> = emptyList(),
    val choisis: List<String> = emptyList(),
)

/** Corps de `PUT /internat/rentree/voeux/famille` : remplace les vœux de l'enfant pour l'année. */
@Serializable
data class VoeuxFamilleSaisie(
    @SerialName("annee_id") val anneeId: String,
    @SerialName("eleve_id") val eleveId: String,
    val avec: List<String>,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object InternatVoeux {
    val MODULE = Module("INTERNAT_VOEUX", "Internat : vœux de cohabitation", 176, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val CHEMIN_ANNEES = "/internat/rentree/voeux/famille/annees"
    const val CHEMIN_VOEUX = "/internat/rentree/voeux/famille"

    /** Trois vœux au plus : le serveur le revérifie ; l'appli n'en propose pas davantage. */
    const val MAX = 3

    const val AUCUNE_ANNEE = "Aucun vœu de cohabitation n'est à saisir pour le moment."
    const val AUCUN_CAMARADE = "Aucun camarade de classe interne à proposer."
    const val ENREGISTRE = "Les vœux sont enregistrés."
    const val EXPLICATION =
        "Choisissez jusqu'à trois camarades de classe avec qui votre enfant aimerait partager sa chambre. " +
            "C'est un souhait : l'internat décide de la répartition."
    const val MENTION_WEB = "Les demandes de séparation et l'acceptation de chambre se gèrent sur le web."

    fun cheminVoeux(anneeId: String, eleveId: String) =
        "$CHEMIN_VOEUX?annee_id=${ApiClient.q(anneeId)}&eleve_id=${ApiClient.q(eleveId)}"

    /** « Rentrée 2026-2027 (01/09/2026) ». */
    fun libelleAnnee(a: VoeuxAnneeFamille) = "${a.libelle} · rentrée le ${Sorties.date(a.rentree)}"

    /** Par rentrée, puis prénom, puis identifiants (ordre stable). */
    fun ordonner(l: List<VoeuxAnneeFamille>): List<VoeuxAnneeFamille> =
        l.sortedWith(compareBy<VoeuxAnneeFamille> { it.rentree }.thenBy { it.prenom }.thenBy { it.eleveId }.thenBy { it.anneeId })

    /** « Camille Durand ». */
    fun nom(c: CamaradeVoeu) = "${c.prenom} ${c.nom}".trim()

    /** Nom d'un camarade d'après son identifiant ; un identifiant inconnu n'est jamais affiché. */
    fun nomDe(v: VoeuxFamille, id: String): String? = v.camarades.firstOrNull { it.eleveId == id }?.let(::nom)

    /** Les choix connus du serveur parmi les camarades proposés, dans leur ordre de préférence, sans doublon. */
    fun choixInitiaux(v: VoeuxFamille): List<String> {
        val permis = v.camarades.map { it.eleveId }.toSet()
        return v.choisis.filter { it in permis }.distinct().take(MAX)
    }

    fun peutAjouter(choix: List<String>, id: String) = id !in choix && choix.size < MAX

    fun ajouter(choix: List<String>, id: String): List<String> = if (peutAjouter(choix, id)) choix + id else choix

    fun retirer(choix: List<String>, id: String): List<String> = choix.filter { it != id }

    /** Remonte un choix d'un rang (plus souhaité) ; sans effet pour le premier ou un inconnu. */
    fun monter(choix: List<String>, id: String): List<String> {
        val i = choix.indexOf(id)
        if (i <= 0) return choix
        return choix.toMutableList().also { it[i] = it[i - 1]; it[i - 1] = id }
    }

    /** Camarades encore proposables : ni déjà choisis, ni au-delà du maximum. */
    fun proposables(v: VoeuxFamille, choix: List<String>): List<CamaradeVoeu> =
        if (choix.size >= MAX) emptyList() else v.camarades.filter { it.eleveId !in choix }

    /** Rien à enregistrer tant que le brouillon est celui du serveur. */
    fun modifie(v: VoeuxFamille, choix: List<String>) = choix != choixInitiaux(v)

    /** « 1. Camille Durand » ; le rang suit l'ordre de préférence. */
    fun ligneChoix(v: VoeuxFamille, id: String, rang: Int): String = "$rang. ${nomDe(v, id) ?: "Camarade"}"

    /** Résumé en une phrase de ce que la famille a choisi. */
    fun resume(v: VoeuxFamille, choix: List<String>): String = when (choix.size) {
        0 -> "Aucun vœu pour le moment."
        else -> "Vœux : " + choix.mapIndexed { i, id -> ligneChoix(v, id, i + 1) }.joinToString(" ; ")
    }

    fun corps(a: VoeuxAnneeFamille, choix: List<String>) = VoeuxFamilleSaisie(a.anneeId, a.eleveId, choix)

    /** Intentions sœurs d'un enfant pour une année : après un succès, les clés des anciens choix sont oubliées. */
    fun famille(a: VoeuxAnneeFamille) = "internat-voeux:${a.eleveId}:${a.anneeId}:"

    fun intention(a: VoeuxAnneeFamille, choix: List<String>) = famille(a) + choix.joinToString(",")
}

// ---------- Appels ----------

/** Années de répartition ouvertes aux vœux, par enfant interne du compte. */
suspend fun ApiClient.anneesVoeuxFamille(): List<VoeuxAnneeFamille> =
    get(InternatVoeux.CHEMIN_ANNEES, ListSerializer(VoeuxAnneeFamille.serializer()))

/** Camarades proposés et choix actuels de l'enfant pour l'année. */
suspend fun ApiClient.voeuxFamille(anneeId: String, eleveId: String): VoeuxFamille =
    get(InternatVoeux.cheminVoeux(anneeId, eleveId), VoeuxFamille.serializer())

/** Remplace les vœux de l'enfant (trois au plus). `cle` : clé d'idempotence rejouée en cas de doute. */
suspend fun ApiClient.saisirVoeuxFamille(corps: VoeuxFamilleSaisie, cle: String? = null): VoeuxFamille =
    put(
        InternatVoeux.CHEMIN_VOEUX,
        json.encodeToString(VoeuxFamilleSaisie.serializer(), corps),
        VoeuxFamille.serializer(),
        cle = cle,
    )
