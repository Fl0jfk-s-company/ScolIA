package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Assistant, questions sur les documents de l'établissement (socle 30, CH7b serveur, CH9 appli). */
class AssistantTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val reponse = """{"reponse":"Les téléphones sont interdits dans la cour (Règlement intérieur).","sources":[{"id":"d1","titre":"Règlement intérieur","extrait":"… téléphones portables interdits …"}],"mention":"Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser."}"""
    private val sansModele = """{"reponse":null,"sources":[{"id":"d1","titre":"Règlement","extrait":"x"},{"id":"d2","titre":"Charte","extrait":""}],"mention":""}"""
    private val vide = """{"reponse":null,"sources":[],"mention":"m"}"""

    @Test
    fun module_pour_le_personnel_autorise_seulement() {
        val droits = listOf(Droit("ia.utiliser", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droits).contient(MODULE_ASSISTANT))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_ASSISTANT))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("ia.utiliser", "mes_classes"))).contient(MODULE_ASSISTANT))
        assertFalse(Capacites.espacePour(me("parent"), droits).contient(MODULE_ASSISTANT))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), droits).contient(MODULE_ASSISTANT))
    }

    @Test
    fun question_controlee_avant_envoi() {
        assertEquals("Posez votre question en quelques mots.", Assistant.erreur("  \n "))
        assertNull(Assistant.erreur("Horaires du CDI ?"))
        assertNull(Assistant.erreur("é".repeat(Assistant.MAX_QUESTION)))
        assertEquals("Question de 500 caractères au plus.", Assistant.erreur("a".repeat(Assistant.MAX_QUESTION + 1)))
    }

    @Test
    fun question_envoyee_nette_et_reponse_avec_sources() = runTest {
        val s = FauxServeur(mapOf("POST /ia/documents/question" to ReponseHttp(200, reponse)))
        val r = client(s).questionDocuments(Assistant.corps("  Téléphones en cour ? \r\n"))
        val j = Json.parseToJsonElement(s.recues.single().corps!!).jsonObject
        assertEquals(setOf("question"), j.keys)
        assertEquals("Téléphones en cour ?", j["question"]!!.jsonPrimitive.content)
        assertTrue(Assistant.texteReponse(r).startsWith("Les téléphones"))
        assertEquals(1, r.sources.size)
        assertEquals("1 document trouvé.", Assistant.resume(r))
        assertEquals("Règlement intérieur" to "… téléphones portables interdits …", Assistant.lignesSource(r.sources[0]))
    }

    @Test
    fun sans_modele_les_sources_seules_et_la_mention_par_defaut() = runTest {
        val s = FauxServeur(mapOf("POST /ia/documents/rechercher" to ReponseHttp(200, sansModele)))
        val r = client(s).rechercherDocuments(Assistant.corps("règlement"))
        assertNull(r.reponse)
        assertEquals(Assistant.SOURCES_SEULES, Assistant.texteReponse(r))
        assertEquals(Assistant.MENTION, Assistant.mention(r))
        assertEquals("2 documents trouvés.", Assistant.resume(r))
    }

    @Test
    fun rien_trouve_aucune_reponse_inventee() = runTest {
        val s = FauxServeur(mapOf("POST /ia/documents/question" to ReponseHttp(200, vide)))
        val r = client(s).questionDocuments(Assistant.corps("question sans réponse"))
        assertEquals(Assistant.AUCUNE_SOURCE, Assistant.texteReponse(r))
        assertEquals("Aucun document ne correspond.", Assistant.resume(r))
    }

    @Test
    fun refus_du_serveur_remonte_en_erreur() = runTest {
        val s = FauxServeur(mapOf("POST /ia/documents/question" to ReponseHttp(403, """{"error":"refus"}""")))
        var refuse = false
        try { client(s).questionDocuments(Assistant.corps("q")) } catch (e: ErreurApi) { refuse = true }
        assertTrue(refuse)
        assertTrue("/ia/documents/question".startsWith(Assistant.PREFIXE_CHEMINS))
    }
}
