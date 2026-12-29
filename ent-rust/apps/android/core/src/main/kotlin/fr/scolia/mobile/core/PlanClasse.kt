package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Plan de classe (N5) ----------
// Sources : `ent-types/src/plan_classe.rs` et `ent-db/src/plan_classe.rs`. Le professeur lit le plan en classe et échange
// des places ; la taille de la grille se règle sur le web. Le serveur juge le droit et la version.

@Serializable
data class CoursPlan(
    @SerialName("cours_id") val coursId: String,
    val libelle: String = "",
    val cible: String = "",
)

@Serializable
data class PlacePlan(val rang: Int, val colonne: Int, @SerialName("eleve_id") val eleveId: String)

@Serializable
data class ElevePlan(val id: String, val nom: String = "", val prenom: String = "")

@Serializable
data class PlanClasse(
    @SerialName("cours_id") val coursId: String,
    val libelle: String = "",
    val cible: String = "",
    val rangees: Int = 1,
    val colonnes: Int = 1,
    val version: Int = 0,
    val places: List<PlacePlan> = emptyList(),
    val eleves: List<ElevePlan> = emptyList(),
    val modifiable: Boolean = false,
)

@Serializable
data class PlanClasseBody(val rangees: Int, val colonnes: Int, val version: Int, val places: List<PlacePlan>)

/** Logique d'écran pure (testée hors Android). */
object PlanClasseRegles {
    val MODULE = Module("PLAN_CLASSE", "Plan de classe", 75, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.enseigne && c.a("cahier.ecrire") }

    fun occupant(p: PlanClasse, rang: Int, colonne: Int): String? =
        p.places.firstOrNull { it.rang == rang && it.colonne == colonne }?.eleveId

    fun nom(p: PlanClasse, eleveId: String): String =
        p.eleves.firstOrNull { it.id == eleveId }?.let { "${it.prenom} ${it.nom}".trim() } ?: ""

    fun sansPlace(p: PlanClasse): List<ElevePlan> = p.places.map { it.eleveId }.toSet().let { pris -> p.eleves.filter { it.id !in pris } }

    /** Installe l'élève à cette place : l'occupant prend la place quittée, ou redevient à placer. */
    fun deplacer(p: PlanClasse, eleveId: String, rang: Int, colonne: Int): PlanClasse {
        val origine = p.places.firstOrNull { it.eleveId == eleveId }
        val occupant = occupant(p, rang, colonne)?.takeIf { it != eleveId }
        val restantes = p.places.filter { it.eleveId != eleveId && !(it.rang == rang && it.colonne == colonne) }
        val echange = if (occupant != null && origine != null) listOf(PlacePlan(origine.rang, origine.colonne, occupant)) else emptyList()
        return p.copy(places = (restantes + echange + PlacePlan(rang, colonne, eleveId)).sortedWith(compareBy({ it.rang }, { it.colonne })))
    }

    fun corps(p: PlanClasse) = PlanClasseBody(p.rangees, p.colonnes, p.version, p.places)

    fun intention(p: PlanClasse): String = "plan-classe:${p.coursId}:${p.version}:${p.places.hashCode()}"
}

// ---------- Appels ----------

suspend fun ApiClient.coursDuPlan(): List<CoursPlan> = get("/cahier/c2/cours", ListSerializer(CoursPlan.serializer()))

suspend fun ApiClient.planClasse(coursId: String): PlanClasse =
    get("/cahier/plan-classe/cours/${ApiClient.seg(coursId)}", PlanClasse.serializer())

suspend fun ApiClient.enregistrerPlanClasse(coursId: String, corps: PlanClasseBody, cle: String? = null): PlanClasse =
    put(
        "/cahier/plan-classe/cours/${ApiClient.seg(coursId)}",
        json.encodeToString(PlanClasseBody.serializer(), corps),
        PlanClasse.serializer(),
        cle = cle,
    )
