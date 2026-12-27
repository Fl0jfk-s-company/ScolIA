package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Famille, « Signaler un changement » (socle 4, A7). */
class DemandesFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(DemandesFamille.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(DemandesFamille.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(DemandesFamille.MODULE))
    }

    @Test
    fun venir_chercher_reserve_a_qui_autorise_les_sorties() {
        assertTrue("remise" in DemandesFamille.cibles(true))
        assertFalse("remise" in DemandesFamille.cibles(false))
    }

    @Test
    fun seuls_les_champs_de_la_cible_partent() {
        val s = SaisieChangement(adresse = " 1 rue A ", nom = "Roy", texte = "secret", telephone = "0600000000")
        assertEquals(ChampsDemande(adresse = "1 rue A"), DemandesFamille.corps("e", "adresse", s)?.champs)
        assertNull(DemandesFamille.corps("e", "contact_urgence", s))
        assertNull(DemandesFamille.corps("e", "situation", SaisieChangement(texte = "oui")))
    }

    @Test
    fun assurance_exige_dates_et_garantie() {
        val s = SaisieChangement(assureur = "MAE", du = "01/09/2027", au = "31/08/2028")
        val c = DemandesFamille.corps("e", "assurance", s)!!.champs
        assertEquals("2027-09-01", c.du)
        assertEquals(listOf("responsabilite_civile"), c.garanties)
        assertNull(DemandesFamille.corps("e", "assurance", s.copy(civile = false)))
        assertNull(DemandesFamille.corps("e", "assurance", s.copy(au = "01/01/2020")))
        assertNotEquals(
            DemandesFamille.intention(DemandesFamille.corps("e", "assurance", s)!!),
            DemandesFamille.intention(DemandesFamille.corps("e", "assurance", s.copy(accident = true))!!),
        )
    }

    @Test
    fun relire_deposer_retirer() = runTest {
        val liste = """[{"id":"d1","eleve_id":"e","eleve_nom":"Léa Roy","cible":"adresse","champs":{"adresse":"1 rue A"},"statut":"en_attente","decision_motif":null,"cree_le":"2027-03-08T14:30:00Z","demandeur":null,"alertes":[]}]"""
        val s = FauxServeur(
            mapOf(
                "GET /dossier/demandes-famille/mes" to ReponseHttp(200, liste),
                "POST /dossier/demandes-famille/mes" to ReponseHttp(201, ""),
                "POST /dossier/demandes-famille/mes/d1/retirer" to ReponseHttp(204, ""),
            ),
        )
        val d = client(s).mesDemandesFamille().single()
        assertTrue(DemandesFamille.retirable(d))
        assertEquals("1 rue A", DemandesFamille.resume(d.champs))
        client(s).deposerDemandeFamille(DemandeFamilleBody("e", "adresse", ChampsDemande(adresse = "2 rue B")), "k1")
        assertEquals("k1", s.recues.last().entetes["Idempotency-Key"])
        assertTrue(s.recues.last().corps!!.contains("\"eleve_id\":\"e\""))
        client(s).retirerDemandeFamille("d1")
        assertEquals("cle-neuve", s.recues.last().entetes["Idempotency-Key"])
    }
}
