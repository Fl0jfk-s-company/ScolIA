package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Documents, classement des scans (socle 7, L5 D11) : visibilité, proposition de l'élève, validation, requête, contrat. */
class ClassementScansTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun ctx(profil: Profil, vararg actions: String) = ContexteModule(profil, actions.map { Droit(it, "etablissement") }, false, emptySet())

    private val eleves = listOf(
        EleveLigne("e1", "Nora", "Durand"),
        EleveLigne("e2", "Éloïse", "Le Gall"),
        EleveLigne("e3", "Léo", "Martin"),
        EleveLigne("e4", "Léa", "Martin"),
    )

    @Test
    fun visible_avec_le_droit_de_deposer() {
        assertTrue(ClassementScans.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, "documents.deposer")))
        assertFalse(ClassementScans.DECLARATION.visiblePour(ctx(Profil.PERSONNEL)))
        assertFalse(ClassementScans.DECLARATION.visiblePour(ctx(Profil.FAMILLE, "documents.deposer")))
        assertFalse(ClassementScans.DECLARATION.visiblePour(ctx(Profil.ELEVE, "documents.deposer")))
        assertEquals(218, ClassementScans.MODULE.ordre)
    }

    @Test
    fun un_seul_eleve_reconnu_sinon_rien() {
        // Mêmes cas que le test du web (`modele.rs`).
        assertEquals("e1", ClassementScans.proposer("assurance_DURAND-nora 2026.pdf", eleves)?.id)
        assertEquals("e2", ClassementScans.proposer("Eloise Le Gall.jpg", eleves)?.id)
        assertNull(ClassementScans.proposer("martin.pdf", eleves))
        assertNull(ClassementScans.proposer("martin_lea_et_leo.pdf", eleves))
        assertNull(ClassementScans.proposer("scan0001.pdf", eleves))
        assertEquals(listOf("assurance", "durand", "nora"), ClassementScans.termesDeRecherche("assurance_DURAND-nora 2026.pdf").sorted())
    }

    @Test
    fun types_et_validation() {
        assertEquals("application/pdf", ClassementScans.typeMime("a.PDF", null))
        assertEquals("image/png", ClassementScans.typeMime("a.png", null))
        assertEquals("image/jpeg", ClassementScans.typeMime("sans_extension", "image/jpeg"))
        assertNull(ClassementScans.typeMime("a.docx", "application/msword"))
        assertEquals("Fichier non accepté (PDF, JPEG ou PNG).", ClassementScans.erreurFichier(null, 10))
        assertEquals("Fichier vide.", ClassementScans.erreurFichier("application/pdf", 0))
        assertTrue(ClassementScans.erreurFichier("application/pdf", ClassementScans.OCTETS_MAX + 1)!!.contains("web"))
        assertNull(ClassementScans.erreurFichier("application/pdf", 1000))
        assertEquals("Pièce numérisée : a.pdf", ClassementScans.titre("  ", "a.pdf"))
        assertEquals(200, ClassementScans.titre("x".repeat(300), "a.pdf").length)
        assertEquals("Élève à choisir", ClassementScans.etat(null, false, null))
        assertEquals("Proposé, à vérifier", ClassementScans.etat(eleves[0], true, null))
        assertEquals("Prêt à ranger", ClassementScans.etat(eleves[0], false, null))
        assertEquals("Fichier vide.", ClassementScans.etat(eleves[0], false, "Fichier vide."))
        assertEquals("2 scans rangés, 1 refusé(s) : la raison est indiquée sur chaque ligne.", ClassementScans.phraseBilan(2, 1))
        assertEquals("Aucun scan rangé.", ClassementScans.phraseBilan(0, 0))
    }

    @Test
    fun lecture_bornee_au_plafond() {
        assertEquals(listOf<Byte>(1, 2, 3), ClassementScans.lireBorne(byteArrayOf(1, 2, 3).inputStream()).toList())
        assertEquals(0, ClassementScans.lireBorne(byteArrayOf().inputStream()).size)
        // Un flux sans fin (taille non annoncée) s'arrête juste après le plafond, et la ligne est refusée.
        val sansFin = object : java.io.InputStream() { override fun read() = 7 }
        val lu = ClassementScans.lireBorne(sansFin)
        assertEquals(ClassementScans.OCTETS_MAX + 1, lu.size)
        assertTrue(ClassementScans.erreurFichier("application/pdf", lu.size)!!.contains("web"))
    }

    @Test
    fun depot_requete_json() = runTest {
        val s = FauxServeur(mapOf("POST /eleves/e1/documents" to ReponseHttp(201, """{"id":"d1","eleve_id":"e1","titre":"t","tiroir":"scolaire","confidentialite":"standard","source":"upload","code":null,"accessible":true}""")))
        val corps = ClassementScans.corps("Bulletin", "b.pdf", "scolaire", "application/pdf", byteArrayOf(1, 2, 3))
        val r = client(s).rangerScan("e1", corps, "k1")
        assertEquals("d1", r.id)
        val q = s.recues.single()
        assertTrue(q.corps!!.contains("\"tiroir\":\"scolaire\""))
        assertTrue(q.corps!!.contains("\"confidentialite\":\"standard\""))
        assertTrue(q.corps!!.contains("\"mime_type\":\"application/pdf\""))
        assertTrue(q.corps!!.contains("\"contenu_base64\":\"AQID\""))
        assertTrue(q.corps!!.contains("\"titre\":\"Bulletin : b.pdf\""))
    }

    @Test
    fun candidats_reunis_sans_doublon() = runTest {
        val liste = """{"eleves":[{"id":"e1","prenom":"Nora","nom":"Durand"}],"total":1,"decalage":0,"limite":50}"""
        val s = FauxServeur(
            mapOf(
                "GET /eleves/liste?q=durand&limite=50&decalage=0" to ReponseHttp(200, liste),
                "GET /eleves/liste?q=assurance&limite=50&decalage=0" to ReponseHttp(200, """{"eleves":[],"total":0,"decalage":0,"limite":50}"""),
                "GET /eleves/liste?q=nora&limite=50&decalage=0" to ReponseHttp(200, liste),
            ),
        )
        val c = client(s).candidatsScan("assurance_durand_nora.pdf")
        assertEquals(listOf("e1"), c.map { it.id })
    }

    @Test
    fun contrat_classement_scans() = runTest {
        ContratModule.verifier(
            "classement_scans",
            mapOf("ranger" to { c -> c.rangerScan("e1", ClassementScans.corps("Pièce numérisée", "assurance_durand_nora.pdf", "administratif", "application/pdf", byteArrayOf(37, 80, 68, 70))) }),
        )
    }
}
