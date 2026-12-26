package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Écrire à un service de l'établissement (famille, élève) : décodage, validation, requêtes, droits, contrat. */
class EcrireEtablissementTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val boites = """[
      {"boite_id":"b2","libelle":"Secrétariat","delai_vise_jours":1,"message_accueil":null,"ouverte_maintenant":true,"horaires":[],"bandeau_urgence":""},
      {"boite_id":"b1","libelle":"Vie scolaire","delai_vise_jours":3,"message_accueil":"Bonjour","ouverte_maintenant":false,"horaires":[{"jour_iso":1,"debut":"08:00:00","fin":"17:00:00"}],"bandeau_urgence":"15"}]"""

    @Test
    fun lecture_tri_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /messagerie/eleves/e1/boites" to ReponseHttp(200, boites)))
        val l = EcrireEtablissement.trier(client(s).boitesEcrivables("e1"))
        assertEquals(listOf("Secrétariat", "Vie scolaire"), l.map { it.libelle })
        assertEquals("réponse visée sous 1 jour", EcrireEtablissement.detail(l[0]))
        assertEquals("réponse visée sous 3 jours · fermé en ce moment", EcrireEtablissement.detail(l[1]))
        assertEquals("lundi 08h00–17h00", EcrireEtablissement.horaire(l[1].horaires.single()))
    }

    @Test
    fun validation_et_nettoyage() {
        assertEquals("Donnez un objet à votre message.", EcrireEtablissement.erreur("  ", "x"))
        assertEquals("Écrivez votre message.", EcrireEtablissement.erreur("Objet", " \n"))
        assertEquals("Objet de 200 caractères au plus.", EcrireEtablissement.erreur("a".repeat(201), "x"))
        assertEquals("Message de 20000 caractères au plus.", EcrireEtablissement.erreur("Objet", "a".repeat(20_001)))
        assertNull(EcrireEtablissement.erreur("Objet", "Bonjour"))
        assertEquals(NouveauMessageBoite("e1", "Objet", "a\nb"), EcrireEtablissement.corps("e1", " Objet ", "a\r\nb\r"))
    }

    @Test
    fun ecrire_envoie_le_bon_corps_et_la_reponse_auto() = runTest {
        val s = FauxServeur(mapOf("POST /messagerie/boites/b1/fils" to ReponseHttp(201, """{"fil_id":"f1","message_id":"m1","reponse_auto":"Fermé.","urgence":false}""")))
        val c = EcrireEtablissement.corps("e1", "Absence", "Léa sera absente")
        val r = client(s).ecrireABoite("b1", c, "k1")
        assertEquals("""{"eleve_id":"e1","sujet":"Absence","corps":"Léa sera absente"}""", s.recues.last().corps)
        assertEquals("Message envoyé. Fermé.", EcrireEtablissement.libelleEnvoye(r))
        assertEquals("Message envoyé.", EcrireEtablissement.libelleEnvoye(OuvertureBoite("f1")))
    }

    @Test
    fun intention_suit_le_texte_et_la_famille() {
        val a = EcrireEtablissement.corps("e1", "Objet", "Un")
        val b = EcrireEtablissement.corps("e1", "Objet", "Deux")
        assertNotEquals(EcrireEtablissement.intention("b1", a), EcrireEtablissement.intention("b1", b))
        assertTrue(EcrireEtablissement.intention("b1", a).startsWith(EcrireEtablissement.famille("b1", "e1")))
    }

    @Test
    fun le_module_se_montre_aux_familles_et_aux_eleves() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(EcrireEtablissement.MODULE))
        assertTrue(Capacites.espacePour(me("eleve"), emptyList()).contient(EcrireEtablissement.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(EcrireEtablissement.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "ecrire_etablissement",
            mapOf(
                "boites" to { c -> c.boitesEcrivables("e1") },
                "ecrire" to { c -> c.ecrireABoite("b1", NouveauMessageBoite("e1", "Objet", "Bonjour")) },
            ),
        )
    }
}
