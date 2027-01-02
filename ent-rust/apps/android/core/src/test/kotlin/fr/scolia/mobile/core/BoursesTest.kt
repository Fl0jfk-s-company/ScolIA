package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Bourses et aides de la famille (socle 26) : décodage du JSON serveur, montants en centimes, lignes d'affichage. */
class BoursesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val dossiers = """[{"id":"d1","eleve_id":"e1","eleve_nom":"Martin","eleve_prenom":"Léa","annee_scolaire":"2026-2027",
      "campagne_libelle":"Bourses 2026","statut":"accordee","statut_libelle":"Bourse accordée","echelon":4,
      "montant_annuel_centimes":45001,"trimestres_centimes":[15001,15000,15000],"mode_versement":"deduction","motif_libelle":null,
      "decide_le":"2026-12-01T10:00:00Z","champ_futur":1},
      {"id":"d2","eleve_id":"e2","eleve_nom":"Martin","eleve_prenom":"Tom","annee_scolaire":"2026-2027","campagne_libelle":"Bourses 2026",
       "statut":"refusee","statut_libelle":"Bourse refusée","echelon":null,"montant_annuel_centimes":null,"trimestres_centimes":null,
       "mode_versement":null,"motif_libelle":"Des pièces justificatives manquent au dossier"}]"""

    private val aides = """{"primes":[{"eleve_prenom":"Léa","nature_libelle":"Prime d'internat","montant_centimes":15000,"annee_scolaire":"2026-2027"}],
      "aides_locales":[{"eleve_prenom":"Léa","dispositif_libelle":"Voyage région","financeur_libelle":"Région","cible_libelle":"Voyage scolaire",
      "montant_centimes":30000,"annee_scolaire":"2026-2027"}]}"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_BOURSES))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_BOURSES))
        assertTrue(Capacites.espacePour(me("eleve", "el1").copy(eleveMajeur = true), emptyList()).contient(MODULE_BOURSES))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("bourses.gerer", "etablissement"))).contient(MODULE_BOURSES))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_les_dossiers_et_les_aides() = runTest {
        val s = FauxServeur(mapOf("GET /moi/bourses" to ReponseHttp(200, dossiers), "GET /moi/aides" to ReponseHttp(200, aides)))
        val d = client(s).mesBourses()
        assertEquals(2, d.size)
        assertEquals(listOf(15001L, 15000L, 15000L), d[0].trimestresCentimes)
        assertEquals(null, d[1].montantAnnuelCentimes)
        val a = client(s).mesAides()
        assertEquals(1, a.primes.size)
        assertEquals("Région", a.aidesLocales[0].financeurLibelle)
        assertFalse(Bourses.vide(d, a))
        assertTrue(Bourses.vide(emptyList(), AidesFamille()))
    }

    @Test
    fun les_montants_restent_des_centimes_entiers() {
        assertEquals("450,01 €", Bourses.euros(45001))
        assertEquals("0,05 €", Bourses.euros(5))
        assertEquals("-1,00 €", Bourses.euros(-100))
        assertEquals("0,00 €", Bourses.euros(0))
    }

    @Test
    fun lignes_d_un_dossier_accorde_et_d_un_refus() = runTest {
        val d = client(FauxServeur(mapOf("GET /moi/bourses" to ReponseHttp(200, dossiers)))).mesBourses()
        assertEquals(
            listOf("Échelon : 4", "Montant annuel : 450,01 €", "Déduite de la facture de l'établissement", "1er trimestre : 150,01 €", "2e trimestre : 150,00 €", "3e trimestre : 150,00 €"),
            Bourses.lignes(d[0]),
        )
        assertEquals(listOf("Motif : Des pièces justificatives manquent au dossier"), Bourses.lignes(d[1]))
        assertEquals("Léa — Prime d'internat 2026-2027 : 150,00 €", Bourses.libellePrime(PrimeFamille("Léa", "Prime d'internat", 15000, "2026-2027")))
    }
}
