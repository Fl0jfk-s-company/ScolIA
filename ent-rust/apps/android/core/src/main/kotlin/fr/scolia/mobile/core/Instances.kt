package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable

// ---------- Instances et vie démocratique (socle 46, lots DEM0 et DEM1), lecture seule ----------
// Sources : `ent-api/src/instances_dem0.rs` (routes `/instances*` et `/mandats/mes`). Le personnel qui lit les notes (droit
// `instances.lire`) voit les instances de l'année, leur composition à une date (jamais de coordonnées : nom et prénom) et ses
// propres mandats. Le serveur juge tout ; créations, mandats, scrutins et saisies restent sur le web (D-003).

/** `GET /instances/annee-courante` : l'année scolaire courante (point d'entrée), ou rien si aucune année n'est ouverte. */
@Serializable
data class AnneeCouranteMobile(
    @SerialName("annee_id") val anneeId: String,
    val libelle: String,
)

/** `GET /instances` : une instance de l'année. */
@Serializable
data class InstanceMobile(
    val id: String,
    @SerialName("type_code") val typeCode: String? = null,
    val libelle: String,
    val du: String,
    val au: String? = null,
    val etat: String,
)

/** `GET /instances/{id}/composition` : seuls les indicateurs utiles à la lecture sont décodés ; les sièges restent sur le web. */
@Serializable
data class CompositionMobile(
    val instance: InstanceMobile,
    val date: String,
    @SerialName("en_exercice_deliberatif") val enExerciceDeliberatif: Int,
    val vacants: Int,
    val complete: Boolean,
)

/** `GET /mandats/mes` : un mandat de la personne connectée. */
@Serializable
data class MandatMobile(
    val id: String,
    @SerialName("instance_id") val instanceId: String,
    @SerialName("instance_libelle") val instanceLibelle: String,
    @SerialName("college_code") val collegeCode: String? = null,
    /** `titulaire` ou `suppleant`. */
    val qualite: String,
    val fondement: String,
    val du: String,
    @SerialName("au_prevu") val auPrevu: String? = null,
    @SerialName("clos_le") val closLe: String? = null,
)

/** Libellés et règles d'affichage (identiques au web, `ent-web-api/src/instances.rs`). */
object Instances {
    val MODULE = Module("INSTANCES", "Instances", 147, "liste")

    /** Visible du personnel qui lit les instances ; le serveur reste seul juge. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && c.aEtablissement("instances.lire")
    }

    fun libelleQualite(q: String) = when (q) {
        "titulaire" -> "Titulaire"
        "suppleant" -> "Suppléant"
        else -> "Qualité à préciser"
    }

    fun libelleFondement(f: String) = when (f) {
        "election" -> "Élu"
        "designation" -> "Désigné"
        "de_droit" -> "De droit"
        "tirage_au_sort" -> "Tiré au sort"
        else -> "Fondement à préciser"
    }

    fun libelleComposition(c: CompositionMobile): String =
        if (c.complete) "Composition complète" else "Composition incomplète : ${c.vacants} siège(s) vacant(s)"

    fun libelleMandat(m: MandatMobile): String {
        val fin = m.closLe?.let { "clos le $it" } ?: m.auPrevu?.let { "jusqu'au $it" } ?: "sans fin prévue"
        return "${libelleQualite(m.qualite)} · ${libelleFondement(m.fondement)} · depuis le ${m.du}, $fin"
    }
}

// ---------- Appels (lecture seule) ----------

suspend fun ApiClient.anneeCouranteInstances(): AnneeCouranteMobile? =
    get("/instances/annee-courante", AnneeCouranteMobile.serializer().nullable)

suspend fun ApiClient.instancesDeLAnnee(annee: String): List<InstanceMobile> =
    get("/instances?annee=${ApiClient.q(annee)}", ListSerializer(InstanceMobile.serializer()))

suspend fun ApiClient.compositionInstance(instance: String, date: String): CompositionMobile =
    get("/instances/${ApiClient.q(instance)}/composition?date=${ApiClient.q(date)}", CompositionMobile.serializer())

suspend fun ApiClient.mesMandatsInstances(): List<MandatMobile> =
    get("/mandats/mes", ListSerializer(MandatMobile.serializer()))
