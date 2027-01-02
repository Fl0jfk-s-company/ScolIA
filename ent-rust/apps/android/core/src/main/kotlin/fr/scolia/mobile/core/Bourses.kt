package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Bourses et aides de la famille (socle 26, lecture seule) ----------
// Sources : `ent-db/src/bourses_b1.rs` (`DossierFamilleVue`, `GET /moi/bourses`) et `ent-db/src/bourses_b6.rs`
// (`AidesFamilleVue`, `GET /moi/aides`). Le serveur décide qui voit quoi (responsable de l'élève ou élève majeur, jamais un
// autre foyer) et ne renvoie que le libellé du motif codé, jamais le texte libre. Montants en centimes entiers. La saisie, la
// décision et les recours restent sur le web (D-003). Aucune lecture ne passe par le cache hors ligne (vie privée).

@Serializable
data class DossierBourseFamille(
    val id: String,
    @SerialName("eleve_id") val eleveId: String = "",
    @SerialName("eleve_nom") val eleveNom: String = "",
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("annee_scolaire") val anneeScolaire: String = "",
    @SerialName("campagne_libelle") val campagneLibelle: String = "",
    val statut: String = "",
    @SerialName("statut_libelle") val statutLibelle: String = "",
    val echelon: Int? = null,
    @SerialName("montant_annuel_centimes") val montantAnnuelCentimes: Long? = null,
    /** Les trois versements trimestriels d'un dossier accordé. */
    @SerialName("trimestres_centimes") val trimestresCentimes: List<Long>? = null,
    @SerialName("mode_versement") val modeVersement: String? = null,
    @SerialName("motif_libelle") val motifLibelle: String? = null,
)

@Serializable
data class PrimeFamille(
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("nature_libelle") val natureLibelle: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("annee_scolaire") val anneeScolaire: String = "",
)

@Serializable
data class AideLocaleFamille(
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("dispositif_libelle") val dispositifLibelle: String = "",
    @SerialName("financeur_libelle") val financeurLibelle: String = "",
    @SerialName("cible_libelle") val cibleLibelle: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("annee_scolaire") val anneeScolaire: String = "",
)

/** `GET /moi/aides` : primes et aides locales dont le règlement est publié. */
@Serializable
data class AidesFamille(
    val primes: List<PrimeFamille> = emptyList(),
    @SerialName("aides_locales") val aidesLocales: List<AideLocaleFamille> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
/** Bourses et aides (socle 26) : décisions, primes, aides locales et fonds des enfants, en lecture seule. Famille seulement. */
val MODULE_BOURSES = Module("BOURSES", "Bourses", 106, "liste")

val DECLARATION_BOURSES = declarer(MODULE_BOURSES) { it.profil == Profil.FAMILLE || (it.profil == Profil.ELEVE && it.eleveMajeur) }

object Bourses {
    val NOMS_TRIMESTRES = listOf("1er trimestre", "2e trimestre", "3e trimestre")

    /** `45000` → « 450,00 € » : arithmétique entière, jamais de flottant. */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val a = kotlin.math.abs(centimes)
        return "$signe${a / 100},${(a % 100).toString().padStart(2, '0')} €"
    }

    fun libelleMode(mode: String?): String = when (mode) {
        "deduction" -> "Déduite de la facture de l'établissement"
        "famille" -> "Versée à la famille"
        else -> ""
    }

    /** Lignes lisibles d'un dossier, dans l'ordre d'affichage. */
    fun lignes(d: DossierBourseFamille): List<String> = buildList {
        d.echelon?.let { add("Échelon : $it") }
        d.montantAnnuelCentimes?.let { add("Montant annuel : ${euros(it)}") }
        libelleMode(d.modeVersement).takeIf { it.isNotEmpty() }?.let { add(it) }
        d.trimestresCentimes?.let { t -> t.zip(NOMS_TRIMESTRES).forEach { (c, n) -> add("$n : ${euros(c)}") } }
        d.motifLibelle?.let { add("Motif : $it") }
    }

    fun libellePrime(p: PrimeFamille) = "${p.elevePrenom} — ${p.natureLibelle} ${p.anneeScolaire} : ${euros(p.montantCentimes)}"

    fun libelleAide(a: AideLocaleFamille) =
        "${a.elevePrenom} — ${a.dispositifLibelle} (${a.financeurLibelle}, ${a.cibleLibelle}) ${a.anneeScolaire} : ${euros(a.montantCentimes)}"

    fun vide(dossiers: List<DossierBourseFamille>, aides: AidesFamille) =
        dossiers.isEmpty() && aides.primes.isEmpty() && aides.aidesLocales.isEmpty()
}

// ---------- Appels ----------

suspend fun ApiClient.mesBourses(): List<DossierBourseFamille> =
    get("/moi/bourses", ListSerializer(DossierBourseFamille.serializer()))

suspend fun ApiClient.mesAides(): AidesFamille = get("/moi/aides", AidesFamille.serializer())
