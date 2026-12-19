package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Appels du jour, côté vie scolaire (socle 12, mobile). */
class VerificationAppelsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val reponse = """{"jour":"2027-03-10","heure_locale":"09:40:00","delai_minutes":10,
      "seances_sans_appel":[
        {"creneau_id":"c1","classe":"2nde A","matiere":"Maths","prof_user_id":"p1","heure_debut":"08:00:00","heure_fin":"09:00:00","etat":"non_fait","minutes_depuis_debut":100,"nb_relances":0},
        {"creneau_id":"c2","classe":"1re B","matiere":"Histoire","prof_user_id":"p2","heure_debut":"09:00:00","heure_fin":"10:00:00","etat":"non_clos","minutes_depuis_debut":40,"nb_relances":2}],
      "incoherences":[{"eleve_id":"e1","nom":"Martin","prenom":"Luc","jour":"2027-03-10","kind":"absent_puis_present","detail":"Absent à 8 h, présent à 9 h"}]}"""

    @Test
    fun module_pour_la_vie_scolaire_avec_le_droit() {
        val droit = listOf(Droit("appel.verifier", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droit).contient(MODULE_VERIFICATION_APPELS))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_VERIFICATION_APPELS))
        assertFalse(Capacites.espacePour(me("parent"), droit).contient(MODULE_VERIFICATION_APPELS))
        assertFalse(Capacites.espacePour(me("eleve"), droit).contient(MODULE_VERIFICATION_APPELS))
    }

    @Test
    fun lecture_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /vs/verification-appels" to ReponseHttp(200, reponse)))
        val v = client(s).verificationAppelsJour()
        val l = VerificationAppels.ordonner(v.seancesSansAppel)
        assertEquals(listOf("c1", "c2"), l.map { it.creneauId }, "la plus en retard d'abord")
        assertEquals("2nde A · Maths", VerificationAppels.titre(l[0]))
        assertEquals("8 h 00 à 9 h 00 · Appel non fait · depuis 100 min", VerificationAppels.detail(l[0]))
        assertEquals("9 h 00 à 10 h 00 · Appel commencé, pas clos · depuis 40 min · relancé 2 fois", VerificationAppels.detail(l[1]))
        assertEquals("Absent puis présent", VerificationAppels.libelleIncoherence(v.incoherences[0].kind))
        assertEquals("Luc Martin", VerificationAppels.nomEleve(v.incoherences[0]))
        assertEquals("2 séance(s) sans appel complet, 1 incohérence(s).", VerificationAppels.resume(v))
        assertEquals("Tous les appels sont faits et cohérents.", VerificationAppels.resume(v.copy(seancesSansAppel = emptyList(), incoherences = emptyList())))
    }

    @Test
    fun relance() = runTest {
        val s = FauxServeur(mapOf("POST /vs/appels/relancer" to ReponseHttp(201, """{"id":"r1","creneau_id":"c1","jour":"2027-03-10","destinataire_user_id":"p1"}""")))
        assertEquals("r1", client(s).relancerAppel("c1", "2027-03-10", "k1").id)
        assertTrue(s.recues[0].corps!!.contains("\"creneau_id\":\"c1\""))
        assertTrue(s.recues[0].corps!!.contains("\"jour\":\"2027-03-10\""))
        assertEquals("vs-relance:c1:2027-03-10", VerificationAppels.intentionRelance("c1", "2027-03-10"))
    }

    @Test
    fun refus_du_serveur_remonte() = runTest {
        val s = FauxServeur(mapOf("GET /vs/verification-appels" to ReponseHttp(403, "interdit")))
        runCatching { client(s).verificationAppelsJour() }.let { assertTrue(it.exceptionOrNull() is ErreurApi.Interdit) }
    }
}
