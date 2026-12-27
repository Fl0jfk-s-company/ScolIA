package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Annuaire interne et mon service (personnels, socle 6, P12). */
class AnnuaireTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun modules_selon_les_droits() {
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"), Droit("personnels.annuaire", "etablissement")))
        assertTrue(prof.contient(Annuaire.MODULE))
        assertTrue(prof.contient(Annuaire.MODULE_SERVICE), "l'enseignant voit ses heures")
        assertEquals(Module.PROFIL, prof.modules.last())
        val secretaire = Capacites.espacePour(me("secretaire"), listOf(Droit("personnels.annuaire", "etablissement")))
        assertTrue(secretaire.contient(Annuaire.MODULE))
        assertFalse(secretaire.contient(Annuaire.MODULE_SERVICE))
        assertFalse(Capacites.espacePour(me("secretaire"), emptyList()).contient(Annuaire.MODULE))
        // Élève et famille : jamais l'annuaire des personnels.
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("personnels.annuaire", "etablissement"))).contient(Annuaire.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Annuaire.MODULE_SERVICE))
    }

    @Test
    fun recherche_nettoyee_et_bornee() {
        assertEquals("rogue potions", Annuaire.recherche("  rogue\tpotions \n"))
        assertEquals(Annuaire.RECHERCHE_MAX, Annuaire.recherche("x".repeat(500)).length)
        assertEquals("", Annuaire.recherche("   "))
    }

    @Test
    fun lignes_en_clair() {
        assertEquals("Severus Rogue · Professeur de potions", Annuaire.ligne(AgentResume("g1", "Severus Rogue", "Professeur de potions")))
        assertEquals("Mme Chen · accès suspendu", Annuaire.ligne(AgentResume("g2", "Mme Chen", null, "suspendu")))
        assertEquals("3 h", Annuaire.heures(3.0))
        assertEquals("1,5 h", Annuaire.heures(1.5))
        assertEquals("2,25 h", Annuaire.heures(2.25))
        val s = ServiceAgent("s1", "Potions", "classe", heuresHebdo = 3.0, du = "2026-09-01", au = "2027-07-04")
        assertEquals("Potions · 3 h par semaine · du 01/09/2026 au 04/07/2027", Annuaire.ligneService(s))
        assertEquals("Potions · 36 h par an · sans intervenant", Annuaire.ligneService(ServiceAgent("s2", "Potions", heuresAnnuelles = 36.0, vacant = true)))
        assertEquals("Service", Annuaire.ligneService(ServiceAgent("s3")))
        assertEquals("18 h attribuées sur 18 h dues", Annuaire.bilanHeures(MesServices("2026-12-05", heuresAttribuees = 18.0, heuresDues = 18.0)))
        assertEquals("6 h attribuées", Annuaire.bilanHeures(MesServices("2026-12-05", heuresAttribuees = 6.0)))
        assertEquals("Point à vérifier avec la direction.", Annuaire.libelleAlerte("inconnue"))
    }

    @Test
    fun la_presence_se_demande_avec_le_droit_et_ne_dit_jamais_le_lieu() {
        val me = Me("u", "x@y.fr", "e", "cpe", null, 1, "complete", "passkey", "mobile", false)
        val avec = Capacites.espacePour(me, listOf(Droit("edt.maintenant_lire", "etablissement")))
        val a = AgentResume("g1", "Severus Rogue", userId = "u1")
        assertTrue(Annuaire.presenceDemandable(a, avec))
        assertFalse(Annuaire.presenceDemandable(a, Capacites.espacePour(me, emptyList())))
        assertFalse(Annuaire.presenceDemandable(a.copy(userId = null), avec))
        assertFalse(Annuaire.presenceDemandable(a.copy(etat = "parti"), avec))
        assertEquals("Pas de cours prévu en ce moment.", Annuaire.phrasePresence(PresenceProfesseur(false)))
    }

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)")

    @Test
    fun routes_appelees() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /personnels/annuaire?q=rogue%20p&limite=50" to ReponseHttp(
                    200,
                    """[{"agent_id":"g1","nom_affiche":"Severus Rogue","fonction_code":"prof","fonction_libelle":"Professeur","famille":"enseignant","etat":"actif","email":"s@x.fr","user_id":null,"identite_restreinte":false}]""",
                ),
                "GET /personnels/moi/services" to ReponseHttp(
                    200,
                    """{"le":"2026-12-05","agent_id":"g1","services":[{"id":"s1","annee_id":"y","matiere_libelle":"Potions","modalite":"classe","heures_hebdo":3.0,"etat":"ouvert","source":"x","vacant":false,"intervenants":[],"alertes":[]}],"heures_attribuees":3.0,"heures_dues":null,"alertes":[{"code":"vacant"}]}""",
                ),
            ),
        )
        val c = client(s)
        assertEquals("Severus Rogue", c.annuaire(Annuaire.recherche(" rogue p ")).single().nomAffiche)
        val m = c.mesServices()
        assertEquals("Potions", m.services.single().matiereLibelle)
        assertEquals(listOf("vacant"), m.alertes.map { it.code })
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = kotlinx.coroutines.test.runTest {
        ContratModule.verifier(
            "annuaire",
            mapOf(
                "annuaire" to { c -> c.annuaire("") },
                "mes_services" to { c -> c.mesServices() },
                "presence" to { c -> assertTrue(c.presenceMaintenant("u1").present) },
            ),
        )
    }
}
