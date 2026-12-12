package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertContentEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Coffre de documents de la famille (socle 7) : décodage, tri, ouverture en octets, erreurs neutres. */
class CoffreDocumentsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)
    private val paris = ZoneId.of("Europe/Paris")

    private val json = """[
      {"mise_a_disposition_id":"m1","document_id":"d1","nature_code":"eleve.bulletin","titre":"Bulletin du 1er trimestre","numero_affiche":"B-2026-004","eleve_id":"e1","sensibilite":"c2","depuis":"2026-12-10T10:00:00Z","premiere_ouverture_le":"2026-12-11T08:00:00Z","numero_version":1,"champ_futur":1},
      {"mise_a_disposition_id":"m2","document_id":"d2","nature_code":"inscriptions.contrat","titre":"Contrat de scolarisation","eleve_id":null,"sensibilite":"c1","depuis":"2026-12-05T10:00:00Z","premiere_ouverture_le":null,"numero_version":2},
      {"mise_a_disposition_id":"m3","document_id":"d3","titre":"Attestation","depuis":"2026-12-12T10:00:00Z"}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Module.DOCUMENTS))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Module.DOCUMENTS))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(Module.DOCUMENTS))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_ordonne_et_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /documents/coffre" to ReponseHttp(200, json)))
        val l = client(s).coffre()
        assertEquals(3, l.size)
        // Nouveaux d'abord (le plus récent en tête), puis les déjà ouverts.
        assertEquals(listOf("m3", "m2", "m1"), CoffreDocuments.ordonner(l).map { it.miseADispositionId })
        assertEquals(2, CoffreDocuments.aOuvrir(l))
        assertEquals("Bulletin du 1er trimestre (n° B-2026-004)", CoffreDocuments.titre(l[0]))
        assertEquals("Reçu le 10/12/2026", CoffreDocuments.detail(l[0], paris))
        assertEquals("Nouveau · Reçu le 05/12/2026", CoffreDocuments.detail(l[1], paris))
        val enfants = listOf(EnfantFamille("e1", "Dupont", "Léa"))
        assertEquals("Léa", CoffreDocuments.enfant(l[0], enfants))
        assertNull(CoffreDocuments.enfant(l[1], enfants))
    }

    @Test
    fun ouvrir_rend_les_octets_sans_les_decoder_en_texte() = runTest {
        val pdf = byteArrayOf(0x25, 0x50, 0x44, 0x46, 0x2D, 0x31, 0x2E, 0x37, 0x0A, 0x00, 0xFF.toByte())
        val s = FauxServeur(mapOf("GET /documents/coffre/m1/fichier" to ReponseHttp(200, "", pdf)))
        val o = client(s).ouvrirDocument("m1")
        assertContentEquals(pdf, o)
        assertTrue(CoffreDocuments.estPdf(o))
        val req = s.recues.single()
        assertTrue(req.binaire)
        assertEquals("application/pdf", req.entetes["Accept"])
        assertEquals("Bearer jeton", req.entetes["Authorization"])
        assertFalse(req.entetes.containsKey("Idempotency-Key"), "lecture : pas de clé d'idempotence")
    }

    @Test
    fun un_contenu_qui_n_est_pas_un_pdf_n_est_pas_affiche() {
        assertFalse(CoffreDocuments.estPdf("<html>".toByteArray()))
        assertFalse(CoffreDocuments.estPdf(ByteArray(0)))
    }

    @Test
    fun document_introuvable_reste_neutre() = runTest {
        val s = FauxServeur(mapOf("GET /documents/coffre/m9/fichier" to ReponseHttp(404, "introuvable")))
        val e = runCatching { client(s).ouvrirDocument("m9") }.exceptionOrNull()
        assertTrue(e is ErreurApi.Introuvable)
    }
}
