package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Apprentissage (socle 51, lecture seule) : décodage des fixtures `contrat/mobile/apprentissage/` (écrites sur la forme des réponses
 * de `ent-api/src/apprentissage_suivi.rs`), chemins appelés, règle de visibilité et libellés.
 */
class ApprentissageTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "apprentissage").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun mes_contrats_decode_visites_et_entretiens() = runTest {
        val s = FauxServeur(mapOf("GET /apprentissage/mes-contrats" to ReponseHttp(200, fixture("mes_contrats"))))
        val c = client(s).mesContratsApprentissage().single()
        assertEquals("BTS-MCO", c.diplomeCode)
        assertEquals("En cours", Apprentissage.libelleEtatContrat(c.etat))
        assertEquals("Confirmée par le maître d'apprentissage", Apprentissage.libelleEtatVisite(c.visites.single().etat))
        assertEquals("Vous avez signé ; en attente des autres parties", Apprentissage.libelleEntretien(c.entretiens.single()))
    }

    @Test
    fun livret_suivis_et_alertes_se_decodent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /apprentissage/mon-livret/c%201" to ReponseHttp(200, fixture("mon_livret")),
                "GET /apprentissage/contrats" to ReponseHttp(200, fixture("contrats")),
                "GET /apprentissage/alertes" to ReponseHttp(200, fixture("alertes")),
            ),
        )
        val c = client(s)
        val l = c.monLivret("c 1").single()
        assertEquals("niveau 3 sur 4", Apprentissage.niveau(l.niveau))
        assertEquals("Formateur", Apprentissage.libelleRole(l.role))
        assertEquals("Léa", c.contratsSuivis().single().prenom)
        assertEquals("Risque de rupture", Apprentissage.libelleNature(c.alertesApprentissage().single().nature))
    }

    @Test
    fun calendrier_de_l_apprenti_decode_et_se_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /apprentissage/mon-calendrier?du=2026-12-14&au=2027-01-13" to ReponseHttp(200, fixture("mon_calendrier"))))
        val jours = client(s).monCalendrierAlternance("2026-12-14", "2027-01-13")
        assertEquals(2, jours.size)
        assertEquals("Au centre de formation", Apprentissage.libelleLieu(jours[0].lieu))
        assertEquals("En entreprise", Apprentissage.libelleLieu(jours[1].lieu))
    }

    @Test
    fun statut_de_l_apprenti_decode_et_se_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/mon-statut" to ReponseHttp(200, fixture("mon_statut"))))
        val periodes = client(s).monStatutApprenant()
        assertEquals(2, periodes.size)
        assertEquals("Élève", Apprentissage.libelleStatut(periodes[0].statut))
        assertEquals("Apprenti", Apprentissage.libelleStatut(periodes[1].statut))
        assertEquals("du 2026-09-01 au 2026-11-02 (exclu)", Apprentissage.libellePeriode(periodes[0].du, periodes[0].au))
        assertEquals("depuis le 2026-11-02", Apprentissage.libellePeriode(periodes[1].du, periodes[1].au))
    }

    @Test
    fun recapitulatifs_employeur_se_decodent_se_libellent_et_se_signalent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /apprentissage/mes-recaps" to ReponseHttp(200, fixture("mes_recaps")),
                "POST /apprentissage/mes-recaps/r%203/signaler" to ReponseHttp(204, ""),
            ),
        )
        val c = client(s)
        val r = c.mesRecapsEmployeur()
        assertEquals("Envoyé à votre employeur", Apprentissage.libelleRecap(r[0]))
        assertEquals("Erreur signalée, en cours de vérification", Apprentissage.libelleRecap(r[1]))
        assertEquals("Pas encore envoyé", Apprentissage.libelleRecap(r[2]))
        assertEquals("après-midi", Apprentissage.libelleDemiJournee(r[0].lignes[0].periode))
        c.signalerRecapEmployeur("r 3", "J'étais présent.")
    }

    @Test
    fun visible_de_l_apprenti_et_du_personnel_qui_suit() {
        val d = Apprentissage.DECLARATION
        fun ctx(p: Profil, vararg actions: String) =
            ContexteModule(p, actions.map { Droit(it, ContexteModule.PORTEE_ETABLISSEMENT) }, false, emptySet())
        assertTrue(d.visiblePour(ctx(Profil.ELEVE)))
        assertTrue(d.visiblePour(ctx(Profil.PERSONNEL, "apprentissage.livret")))
        assertFalse(d.visiblePour(ctx(Profil.PERSONNEL)), "le personnel sans le droit ne voit pas le module")
        assertFalse(d.visiblePour(ctx(Profil.FAMILLE, "apprentissage.livret")))
        assertTrue(RegistreModules.declarations.any { it.module == Apprentissage.MODULE })
    }
}
