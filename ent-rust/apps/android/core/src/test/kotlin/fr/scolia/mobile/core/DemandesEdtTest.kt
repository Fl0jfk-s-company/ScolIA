package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Demandes d'emploi du temps : décodage, libellés, tri, droits d'affichage, corps envoyés, contrat. */
class DemandesEdtTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun d(id: String, nature: String = "deplacement", etat: String = "en_attente_adjoint", demandeur: String = "moi", collegue: String? = null, cree: String = "2026-12-24T09:00:00Z", jour: String? = "2027-01-12") =
        DemandeEdt(id, nature, demandeur, jour, "10:00:00", "11:00:00", collegue, null, null, etat, null, false, cree)

    private val liste = """[
      {"id":"d1","nature":"deplacement","demandeur_user_id":"moi","nouveau_jour":"2027-01-12","heure_debut":"10:00:00","heure_fin":"11:00:00","etat":"en_attente_adjoint","cree_le":"2026-12-24T09:00:00Z","seance_id":"s1"}]"""

    @Test
    fun lecture_et_resume() = runTest {
        val s = FauxServeur(mapOf("GET /edt/demandes" to ReponseHttp(200, liste)))
        val l = client(s).mesDemandesEdt()
        assertEquals("Déplacement d'une séance : le 12/01/2027 de 10:00 à 11:00", DemandesEdt.resume(l[0]))
        assertEquals("En attente de l'adjoint", DemandesEdt.libelleEtat(l[0].etat))
        assertEquals("Échange d'une séance avec celle d'un collègue", DemandesEdt.resume(d("x", "echange")))
        assertEquals("Changement de salle pour une séance", DemandesEdt.resume(d("x", "salle")))
        assertEquals("Séance de rattrapage", DemandesEdt.resume(d("x", "rattrapage", jour = null)))
        assertEquals("Demande", DemandesEdt.libelleNature("autre"))
        assertEquals("État inconnu", DemandesEdt.libelleEtat("autre"))
    }

    @Test
    fun tri_et_gestes_permis() {
        val echange = d("e", "echange", "en_attente_collegue", demandeur = "autre", collegue = "moi", cree = "2026-12-20T09:00:00Z")
        val attente = d("a", cree = "2026-12-22T09:00:00Z")
        val recente = d("b", cree = "2026-12-25T09:00:00Z")
        val close = d("c", etat = "acceptee", cree = "2026-12-26T09:00:00Z")
        assertEquals(listOf("e", "b", "a", "c"), DemandesEdt.trier(listOf(close, attente, recente, echange), "moi").map { it.id })
        assertTrue(DemandesEdt.peutRepondre(echange, "moi"))
        assertFalse(DemandesEdt.peutRepondre(echange, "autre"))
        assertTrue(DemandesEdt.peutAnnuler(attente, "moi"))
        assertFalse(DemandesEdt.peutAnnuler(attente, "autre"))
        assertFalse(DemandesEdt.peutAnnuler(close, "moi"))
    }

    @Test
    fun conflits_decision_et_motif() {
        assertEquals("Bloquant : la salle est déjà occupée", DemandesEdt.libelleConflit(ConflitDemandeEdt("lieu_occupe", true, 1)))
        assertEquals("À vérifier : la classe ou le groupe a déjà un cours à ce moment (2 fois)", DemandesEdt.libelleConflit(ConflitDemandeEdt("public_occupe", false, 2)))
        assertTrue(DemandesEdt.libelleConflit(ConflitDemandeEdt("inconnu", true, 1)).contains("contrôle"))
        val acc = d("a", etat = "acceptee")
        assertEquals("Demande acceptée : l'emploi du temps est mis à jour.", DemandesEdt.libelleDecision(ResultatDemandeEdt(acc, true)))
        assertEquals("Demande non appliquée : elle reste en attente.", DemandesEdt.libelleDecision(ResultatDemandeEdt(acc, false, listOf(ConflitDemandeEdt("lieu_occupe", true)))))
        assertTrue(DemandesEdt.libelleDecision(ResultatDemandeEdt(d("r", etat = "refusee"))).startsWith("Demande refusée"))
        // Un échange accepté n'est pas appliqué par le serveur : l'adjoint doit savoir qu'il reste les séances à déplacer.
        assertEquals(DemandesEdt.ECHANGE_A_FAIRE, DemandesEdt.libelleDecision(ResultatDemandeEdt(d("e", "echange", "acceptee"))))
        assertEquals(null to DemandesEdt.MOTIF_REQUIS, DemandesEdt.motifRefus("   "))
        assertEquals("trop tard" to null, DemandesEdt.motifRefus("  trop tard \r\n"))
        assertNull(DemandesEdt.motifRefus("x".repeat(301)).first)
    }

    @Test
    fun ecritures_envoient_le_bon_corps() = runTest {
        val dem = """{"id":"d1","nature":"echange","demandeur_user_id":"u","etat":"en_attente_adjoint","cree_le":"2026-12-24T09:00:00Z"}"""
        val s = FauxServeur(
            mapOf(
                "POST /edt/demandes/d1/decision" to ReponseHttp(200, """{"demande":$dem,"appliquee":true,"conflits":[]}"""),
                "POST /edt/demandes/d1/echange" to ReponseHttp(200, dem),
                "POST /edt/demandes/d1/annuler" to ReponseHttp(200, dem),
            ),
        )
        val c = client(s)
        assertTrue(c.deciderDemandeEdt("d1", false, "trop tard", "k1").appliquee)
        assertEquals("""{"accepte":false,"motif":"trop tard"}""", s.recues.last().corps)
        c.deciderDemandeEdt("d1", true, null, "k2")
        assertEquals("""{"accepte":true}""", s.recues.last().corps)
        c.repondreEchangeEdt("d1", true, "k3")
        assertEquals("""{"accepte":true}""", s.recues.last().corps)
        c.annulerDemandeEdt("d1", "k4")
        assertEquals("{}", s.recues.last().corps)
        assertTrue(DemandesEdt.intentionDecision("d1", false, "a") != DemandesEdt.intentionDecision("d1", false, "b"))
        assertTrue(DemandesEdt.intentionAnnuler("d1").startsWith(DemandesEdt.FAMILLE_INTENTION))
    }

    @Test
    fun le_module_se_montre_au_personnel_autorise() {
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("edt.demande_faire", "mes_classes")))
        assertTrue(prof.contient(DemandesEdt.MODULE))
        val adjoint = Capacites.espacePour(me("direction"), listOf(Droit("edt.demande_traiter", "etablissement")))
        assertTrue(adjoint.contient(DemandesEdt.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(DemandesEdt.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("edt.demande_faire", "etablissement"))).contient(DemandesEdt.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "demandes_edt",
            mapOf(
                "mes_demandes" to { c -> c.mesDemandesEdt() },
                "file" to { c -> c.fileDemandesEdt() },
                "annuler" to { c -> c.annulerDemandeEdt("d1") },
                "echange" to { c -> c.repondreEchangeEdt("d2", true) },
                "decision" to { c -> c.deciderDemandeEdt("d1", true) },
            ),
        )
    }
}
