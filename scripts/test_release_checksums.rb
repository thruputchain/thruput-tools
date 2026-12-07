require "minitest/autorun"
require "tmpdir"
require "yaml"

class ReleaseChecksumsTest < Minitest::Test
  WORKFLOW = YAML.load_file(File.expand_path("../.github/workflows/release.yml", __dir__))
  CHECKSUM_STEP = WORKFLOW.fetch("jobs").fetch("assemble").fetch("steps").find do |step|
    step["name"] == "Generate aggregate checksums"
  end

  def test_assembly_for_tags_with_and_without_edge_calls
    Dir.mktmpdir do |dir|
      artifacts = File.join(dir, "artifacts")
      Dir.mkdir(artifacts)
      28.times { |i| File.write(File.join(artifacts, "#{i}.tar.gz"), "archive #{i}") }
      assemble = lambda do |asset|
        system({ "EDGE_CALLS_ASSET" => asset }, "bash", "-ec", CHECKSUM_STEP.fetch("run"), chdir: dir)
      end

      assert assemble.call("")
      sums = File.join(artifacts, "SHA256SUMS")
      assert_equal 28, File.readlines(sums).size

      asset = "artifacts/edge-calls.json"
      refute assemble.call(asset), "assembly must detect a missing required manifest"
      File.write(File.join(dir, asset), '{"format":"thruput-edge-calls-v1","calls":[1]}')
      assert assemble.call(asset)
      assert_match(/  edge-calls\.json$/, File.read(sums))

      File.unlink(File.join(artifacts, "0.tar.gz"))
      refute assemble.call(asset), "the manifest cannot replace an archive"
    end
  end
end
