package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- « Mon matériel » (socle 44, RSM-136) : élèves et familles, lecture seule ----------
// Source : `ent-types/src/materiel.rs` (`MonPretDto`). Le serveur choisit les prêts visibles.

@Serializable
data class MonPret(
    val id: String,
    val etiquette: String,
    val libelle: String,
    @SerialName("retour_prevu") val retourPrevu: String,
    @SerialName("en_retard") val enRetard: Boolean = false,
    val enfant: String? = null,
)

object MonMateriel {
    val MODULE = Module("MON_MATERIEL", "Mon matériel", 76, "materiel")

    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.ELEVE || it.profil == Profil.FAMILLE }

    fun titre(p: MonPret): String = listOfNotNull(p.enfant, p.libelle).joinToString(" : ")
}

suspend fun ApiClient.monMateriel(): List<MonPret> = get("/materiel/mon-materiel", ListSerializer(MonPret.serializer()))
